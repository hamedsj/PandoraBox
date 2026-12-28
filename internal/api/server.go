// SPDX-License-Identifier: Apache-2.0
package api

import (
	"bytes"
	"context"
	"io/fs"
	"net/http"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/go-chi/chi/v5"
	"github.com/go-chi/chi/v5/middleware"
	"github.com/hamedsj5/pandorabox/internal/ca"
	"github.com/hamedsj5/pandorabox/internal/collaborator"
	"github.com/hamedsj5/pandorabox/internal/config"
	"github.com/hamedsj5/pandorabox/internal/events"
	"github.com/hamedsj5/pandorabox/internal/ext"
	"github.com/hamedsj5/pandorabox/internal/intruder"
	mcpsrv "github.com/hamedsj5/pandorabox/internal/mcp"
	"github.com/hamedsj5/pandorabox/internal/project"
	"github.com/hamedsj5/pandorabox/internal/proxy"
	"github.com/hamedsj5/pandorabox/internal/storage"
	"github.com/hamedsj5/pandorabox/internal/team"
)

// MCPServerFacade is the subset of mcp.Server that the REST API layer needs.
// Kept here so both the struct field and SetMCPServer agree without drifting.
type MCPServerFacade interface {
	SetDB(*storage.DB)
	SetProject(*project.Manager, *project.AppConfig)
	ChangePort(context.Context, int) error
	Status() mcpsrv.Status
	CallTool(context.Context, string, map[string]interface{}) (map[string]interface{}, error)
	ListTools(context.Context) (map[string]interface{}, error)
}

type Server struct {
	cfg       *config.Config
	ctx       context.Context
	dbMu      sync.RWMutex
	db        *storage.DB
	bus       *events.Bus
	proxy     *proxy.Proxy
	intercept *proxy.InterceptQueue
	ca        *ca.CA
	hub       *Hub
	uiFS      fs.FS
	mcpServer MCPServerFacade

	intruderMgr     *intruder.Manager
	collaboratorMgr *collaborator.Manager
	extMgr          *ext.Manager

	projectMu sync.RWMutex
	project   *project.Manager
	appCfg    *project.AppConfig

	// Team collaboration — both fields may be nil when not in team mode.
	teamClient    *team.Client       // non-nil when connected as a team client
	teamServer    *team.Server       // non-nil when running as team server hub
	teamServerCfg *team.ServerConfig // non-nil in server mode
	isServerMode  bool
}

func NewServer(cfg *config.Config, db *storage.DB, bus *events.Bus, p *proxy.Proxy, intercept *proxy.InterceptQueue, authority *ca.CA) *Server {
	p.SetMiddlewareBus(bus)
	extMgr := ext.NewManager(func(id, text string) {
		bus.Publish(events.Event{Type: events.EventConsoleOutput, Data: events.ConsoleOutputData{
			Source:    "middleware",
			Text:      "[ext:" + id + "] " + text,
			Timestamp: time.Now().UTC().Format(time.RFC3339Nano),
		}})
	})
	p.SetExtensionManager(extMgr)
	// Extensions are global (shared across all projects): load them once from
	// ~/.pandorabox/extensions at startup. Best-effort — a missing dir or a bad
	// extension must never block startup.
	if dir := globalExtensionsDir(); dir != "" {
		_ = extMgr.LoadDir(dir)
	}
	return &Server{
		cfg:             cfg,
		db:              db,
		bus:             bus,
		proxy:           p,
		intercept:       intercept,
		ca:              authority,
		hub:             NewHub(bus),
		intruderMgr:     intruder.NewManager(p, bus),
		collaboratorMgr: collaborator.NewManager(bus),
		extMgr:          extMgr,
	}
}

func (s *Server) SetContext(ctx context.Context) {
	s.ctx = ctx
	s.collaboratorMgr.SetContext(ctx)
}

func (s *Server) SetProject(mgr *project.Manager, appCfg *project.AppConfig) {
	s.projectMu.Lock()
	s.project = mgr
	s.appCfg = appCfg
	s.projectMu.Unlock()
	// Extensions are global (loaded once at startup from ~/.pandorabox/extensions),
	// not per-project, so a project switch does not reload them.
}

// SetTeamClient attaches a running team client to the API server.
func (s *Server) SetTeamClient(c *team.Client) {
	s.teamClient = c
}

// SetTeamServer attaches the team sync server and its config to the API server
// (used in --team-server mode).
func (s *Server) SetTeamServer(srv *team.Server, cfg *team.ServerConfig) {
	s.teamServer = srv
	s.teamServerCfg = cfg
	s.isServerMode = true
}

func (s *Server) SetMCPServer(mcp MCPServerFacade) {
	s.mcpServer = mcp
}

func (s *Server) getDB() *storage.DB {
	s.dbMu.RLock()
	defer s.dbMu.RUnlock()
	return s.db
}

func (s *Server) setDB(db *storage.DB) {
	s.dbMu.Lock()
	s.db = db
	s.dbMu.Unlock()
}

func (s *Server) Handler() http.Handler {
	r := chi.NewRouter()
	r.Use(middleware.Logger)
	r.Use(middleware.Recoverer)
	r.Use(s.hostGuard)   // reject non-local Host (anti DNS-rebinding)
	r.Use(s.strictCORS)  // reflect only the UI's own origin, never "*"

	// Unauthenticated readiness probe (reveals only that the server is up).
	r.Get("/healthz", func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		w.Write([]byte(`{"ok":true}`))
	})

	// WebSocket — origin-checked and token-gated like the API.
	r.With(s.originGuard, s.requireToken).Get("/ws", s.hub.ServeWS)

	// API routes
	r.Route("/api", func(r chi.Router) {
		r.Use(s.originGuard)   // reject cross-origin browser requests
		r.Use(s.requireToken)  // require the per-launch token
		// Proxy control
		r.Post("/proxy/start", s.proxyStart)
		r.Post("/proxy/stop", s.proxyStop)
		r.Get("/proxy/status", s.proxyStatus)
		r.Put("/proxy/config", s.proxyConfig)

		// Traffic history
		r.Get("/requests", s.listRequests)
		r.Get("/requests/export", s.exportRequests)
		r.Get("/requests/grep", s.grepRequests)
		r.Get("/requests/{id}", s.getRequest)
		r.Delete("/requests/{id}", s.deleteRequest)
		r.Put("/requests/{id}/tags", s.updateRequestTags)
		r.Post("/requests/delete-bulk", s.deleteRequestsBulk)
		r.Post("/requests/clear", s.clearRequests)
		r.Get("/requests/{id}/ws-frames", s.getWebSocketFrames)

		// Intercept
		r.Get("/intercept/queue", s.interceptQueue)
		r.Put("/intercept/toggle", s.interceptToggle)
		r.Post("/intercept/forward/{id}", s.interceptForward)
		r.Post("/intercept/forward-all", s.interceptForwardAll)
		r.Post("/intercept/drop-all", s.interceptDropAll)
		r.Post("/intercept/drop/{id}", s.interceptDrop)
		r.Post("/intercept/modify/{id}", s.interceptModify)
		r.Get("/intercept/filter", s.getInterceptFilter)
		r.Put("/intercept/filter", s.setInterceptFilter)

		// Replay
		r.Post("/replay", s.createReplay)
		r.Post("/replay/queue", s.queueReplay)
		r.Get("/replay/{id}", s.getReplay)
		r.Get("/replays", s.listReplays)

		// Body decoding (Brotli/zstd/gzip/deflate) for the web UI
		r.Post("/decode", s.decodeBody)

		// Collaborator: out-of-band (interactsh) sessions, visible to the UI in
		// real time regardless of who started them (browser, CLI, or legacy MCP).
		r.Get("/collaborator/sessions", s.listCollaboratorSessions)
		r.Get("/collaborator/sessions/{id}/interactions", s.getCollaboratorSessionInteractions)
		r.Post("/collaborator/sessions", s.startCollaboratorSession)
		r.Post("/collaborator/sessions/{id}/poll", s.pollCollaboratorSession)
		r.Post("/collaborator/sessions/{id}/stop", s.stopCollaboratorSession)
		r.Post("/collaborator/sessions/{id}/url", s.generateCollaboratorURL)

		// Intruder: marker-driven fuzzing jobs, visible to the UI in real time.
		r.Post("/intruder/start", s.startIntruderJob)
		r.Get("/intruder/{id}/status", s.getIntruderStatus)
		r.Get("/intruder/{id}/results", s.getIntruderResults)
		r.Post("/intruder/{id}/cancel", s.cancelIntruderJob)

		// Match & Replace dry-run (evaluate rules against a captured request)
		r.Get("/matchreplace/test", s.testMatchReplace)

		// Middleware dry-run (run one script against a captured request/response)
		r.Post("/middleware/test", s.testMiddleware)

		// Converter
		r.Get("/converter", s.getConverterConfig)
		r.Put("/converter", s.updateConverterConfig)
		r.Post("/converter/transform", s.converterTransform)
		r.Post("/converter/stack/run", s.converterRunStack)

		// CA cert download
		r.Get("/ca/cert", s.getCACert)

		// Project management
		r.Get("/project", s.getProject)
		r.Put("/project", s.updateProject)
		r.Get("/mcp/status", s.getMCPStatus)
		r.Get("/tools", s.listCodeTools)
		r.Post("/tools/{name}", s.callCodeTool)
		r.Post("/project/save-as", s.projectSaveAs)
		r.Get("/project/recent", s.getRecentProjects)
		r.Get("/project/temp-path", s.getTempProjectPath)
		r.Get("/project/config", s.getProjectConfigByPath)
		r.Post("/project/recent/remove", s.removeRecentProject)
		r.Post("/project/open", s.openProject)
		r.Post("/project/new", s.newProject)

		// Flows
		r.Post("/flows/exec", s.execFlowStep)

		// Team client endpoints (available on any instance)
		r.Get("/team/status", s.teamStatus)
		r.Post("/team/connect", s.teamConnect)
		r.Post("/team/disconnect", s.teamDisconnect)

		// Organizer — IMPORTANT: literal "reorder" routes must come before {id} wildcard
		r.Post("/organizer/folders", s.createOrganizerFolder)
		r.Get("/organizer/folders", s.listOrganizerFolders)
		r.Put("/organizer/folders/reorder", s.reorderOrganizerFolders)
		r.Get("/organizer/folders/{id}", s.getOrganizerFolder)
		r.Put("/organizer/folders/{id}", s.updateOrganizerFolder)
		r.Delete("/organizer/folders/{id}", s.deleteOrganizerFolder)
		r.Post("/organizer/folders/{id}/items", s.addOrganizerItem)
		r.Get("/organizer/folders/{id}/items", s.listOrganizerItems)
		r.Put("/organizer/folders/{id}/items/reorder", s.reorderOrganizerItems)
		r.Put("/organizer/items/{id}", s.updateOrganizerItem)
		r.Delete("/organizer/items/{id}", s.removeOrganizerItem)
		r.Get("/organizer/request/{request_id}/folders", s.getRequestFolders)

		// Admin endpoints (team server mode only)
		r.Get("/admin/status", s.adminStatus)
		r.Get("/admin/members", s.adminListMembers)
		r.Post("/admin/members/{user_id}/kick", s.adminKickMember)
		r.Put("/admin/config", s.adminUpdateConfig)
		r.Post("/admin/password", s.adminSetPassword)
		// Extensions (WASM plugin runtime)
		r.Get("/extensions", s.listExtensions)
		r.Post("/extensions/reload", s.reloadExtensions)
		r.Post("/extensions/{id}/toggle", s.toggleExtension)

		r.Get("/admin/project/export", s.adminExportProject)
		r.Post("/admin/server/restart", s.adminRestartServer)
		r.Post("/admin/project/migrate", s.adminMigrateData)
	})

	// Serve embedded UI for all non-API routes.
	if s.uiFS != nil {
		sub, err := fs.Sub(s.uiFS, "dist")
		if err == nil {
			fileServer := http.FileServer(http.FS(sub))
			indexHTML, _ := fs.ReadFile(sub, "index.html")
			r.Get("/*", func(w http.ResponseWriter, r *http.Request) {
				p := strings.TrimPrefix(r.URL.Path, "/")
				// Serve index.html (with the token injected) for "/" and any SPA
				// route that is not a real asset file.
				if p == "" {
					s.serveIndex(w, indexHTML)
					return
				}
				if f, err := sub.Open(p); err != nil {
					s.serveIndex(w, indexHTML)
					return
				} else {
					f.Close()
				}
				fileServer.ServeHTTP(w, r)
			})
		}
	}

	return r
}

// serveIndex returns index.html with the per-launch API token injected, so the
// UI (same-origin) can authenticate its /api and /ws calls. A cross-origin page
// cannot read this document (no CORS), so the token is not exposed to attackers.
func (s *Server) serveIndex(w http.ResponseWriter, indexHTML []byte) {
	inject := []byte(`<script>window.__PB_TOKEN=` + strconv.Quote(s.cfg.APIToken) + `;</script></head>`)
	out := bytes.Replace(indexHTML, []byte("</head>"), inject, 1)
	w.Header().Set("Content-Type", "text/html; charset=utf-8")
	w.Header().Set("Cache-Control", "no-store")
	w.Write(out)
}

