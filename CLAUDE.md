# CLAUDE.md — PandoraBox

Context for AI assistants (Claude Code) working on this project.

## What this project is

PandoraBox is a programmable MITM proxy (like Burp Suite / Caido) with a compact REST-backed CLI for Claude/LLM agent integration. The legacy MCP server still exists for compatibility but is opt-in. The user is the primary owner. Other engineers may be brought in to implement specific features.

## Build pipeline — always use `make build`

After ANY change to Go or React files, the full pipeline must run:

```bash
make build
# = npm run build  →  cp -r ui/dist cmd/pandorabox/dist  →  go build -o bin/pandorabox
```

**Critical:** `//go:embed dist` in `cmd/pandorabox/embed.go` embeds `cmd/pandorabox/dist` (not `ui/dist`). Running only `npm run build` will NOT update the running binary. Always run `make build`.

## Development modes

```bash
make dev-backend   # Go binary serves embedded UI on :7777
make dev-ui        # Vite HMR dev server (proxies /api + /ws to :7777)
make dev-electron  # Builds Go binary then launches Electron
```

For UI-only iteration: run `make dev-backend` in one terminal, `make dev-ui` in another. Vite's proxy config handles API calls transparently.

## Key non-obvious constraints

### Embed path restriction
`//go:embed all:../../ui/dist` is INVALID — Go doesn't allow `..` in embed paths. The Makefile copies `ui/dist` → `cmd/pandorabox/dist`. Never change this pattern.

### Chrome TLS trust
Root CA and every leaf cert MUST have `SubjectKeyId` (SHA-1 of DER-encoded PKIX public key) and `AuthorityKeyId`. Missing these causes Chrome "Not Secure" even when CA is installed.

### Hop-by-hop headers
`internal/proxy/transport.go` strips `Connection`, `Keep-Alive`, `Transfer-Encoding`, `Upgrade`, `Proxy-*` headers per RFC 7230 §6.1 — on BOTH request and response. This is required; without it, CDNs and servers reject the forwarded request.

### Response framing
After buffering the full response body, the code explicitly sets:
- `resp.ContentLength = int64(len(respBodyBytes))`
- `resp.TransferEncoding = nil`

This prevents `resp.Write()` from emitting a body length that doesn't match reality.

### ALPN
`NextProtos: []string{"http/1.1"}` must be set on the forged TLS config. Without it, Chrome may attempt HTTP/2 framing through the CONNECT tunnel, causing framing errors.

### CONNECT tunnel lifetime
When an upstream request fails inside the MITM loop, use `continue` (not `return`) to keep the tunnel alive for subsequent sub-resources on the same connection. Only `return` when `resp.Close || clientReq.Close`.

### Electron macOS traffic lights
`titleBarStyle: 'default'` in `ui/electron/main.cjs`. This is the native macOS title bar — it sits physically above the web content. Do NOT use `hiddenInset` or `trafficLightPosition`. No spacer div or macOS detection logic is needed in the sidebar.

## Ports
- 8080 — MITM proxy listener
- 7777 — REST API + WebSocket + embedded React UI
- 9090 — legacy MCP server when `serve --enable-mcp` is used

## Security model (do NOT regress — v2.0.1)
The API/proxy are privileged (the DB holds captured credentials; `/api/flows/exec` and middleware run Python). Hardening in `internal/api/security.go` + `cmd/pandorabox/main.go`:
- **Bind `127.0.0.1` by default** (`cfg.ListenHost`, flag `--listen`). Never bind `:port` (all interfaces) again.
- **Per-launch token** (`cfg.APIToken`, written to `~/.pandorabox/api-token`) required on every `/api` and `/ws` request (`requireToken`). The UI gets it injected into `index.html` (`serveIndex`) and sends `X-Pandora-Token` (`ui/src/api/client.ts` `authHeaders`); WS uses `?token=`; the CLI reads the token file.
- **No wildcard CORS** (`strictCORS` reflects only loopback origins), **Origin allow-list** on `/api`+`/ws` (`originGuard`), **Host allow-list** (`hostGuard`, anti DNS-rebinding), and the WS upgrader `CheckOrigin` enforces loopback/empty origin.
- `GET /healthz` is the only unauthenticated route (readiness). The shell/Electron readiness pollers use it, not `/api/*`.

## Go dependencies
- `github.com/go-chi/chi/v5` — HTTP router for API
- `github.com/gorilla/websocket` — WebSocket hub
- `github.com/mark3labs/mcp-go` — legacy MCP compatibility server
- `github.com/spf13/cobra` — CLI subcommands
- `modernc.org/sqlite` — Pure Go SQLite (no CGo, single-binary)
- `github.com/tetratelabs/wazero` — Pure Go WASM runtime for the extension sandbox (`internal/ext`)

## Storage internals (v2.x structural work)
- Request/response bodies + request raw are stored **content-addressed** in a `blobs` table (sha256 dedup); rows hold `body_hash`/`raw_hash`, not inline bytes. Readers resolve via `resolveBody` (hash → blob, else legacy inline). `ListRequests` is near-metadata (keeps request body via a `blobs` join; no response body) and supports keyset paging (`before_id`). Migration "v5" (`migrateBlobsV5`) backfills existing rows idempotently. Deletes run `gcBlobs`.
- WS events are leaned for browsers at the hub edge (`internal/api/ws.go` `leanForBrowser`): `request.captured`/`response.received` drop response body + raw. The bus event stays full so team-sync still relays bodies.
- Large (>8 MiB)/SSE responses stream (`internal/proxy/stream.go`) **only when no transform is active** (`transformActive`: rules/middleware/response-intercept/response-extension). Never change that gate without preserving the buffered path for transforms.
- Retention sweep + `auto_vacuum=INCREMENTAL` bound project size (`internal/storage/retention.go`, `proxy.onCaptured`).

## Extensions (`internal/ext`)
Sandboxed WASM plugins (wazero + WASI). Stdio JSON ABI (packet in / decision out), capability-gated (no FS/net/env unless manifest grants `clock`/`random`). **Global** (shared across all projects), loaded once at startup from `~/.pandorabox/extensions/` — not per-project. Hooks run in `roundTrip` after match-replace/middleware. See `extensions/README.md`.

## UI dependencies
- React 19, React Router v7, Tailwind CSS 3
- TanStack Table v8 + TanStack Virtual v3
- Monaco Editor (request/response inspector)
- Zustand v5 (state management, with `persist` for theme)
- Radix UI (accessible primitives)
- Electron 36 + electron-builder 26

## Native desktop GUI (v2.0, `desktop/`)

As of v2.0 the Electron shell is being replaced by a **native Rust GUI** in
`desktop/` (egui/eframe). It spawns the Go `pandorabox serve` binary as a
sidecar and is a pure REST + WebSocket client of it — the Go backend is
unchanged. See `desktop/README.md` for architecture.

- Build/run: `make rust-dev` (builds the Go binary first, then runs the GUI).
  Release pair: `make desktop-dist`. macOS bundle: `make desktop-bundle-mac`.
- Pinned to Rust 1.84-compatible crates via the MSRV-aware resolver
  (`resolver = "3"`); `egui_extras` is used with `default-features = false` to
  avoid an edition-2024 transitive dep (`mime_guess2`). Upgrading the toolchain
  removes these constraints.
- The GUI owns all state on the UI thread; background work uses the
  `App::spawn` job pattern (worker returns a `FnOnce(&mut App)` applied next
  frame). No new backend endpoints were added — if a page needs data, it uses
  an existing `/api/*` route.
- Electron (`ui/electron/`) is still present and must not be deleted until the
  native app reaches visual parity. Do not add features to Electron.

## Agent CLI notes

The default agent interface is the `pandorabox` CLI (`internal/agentcli`): `status`, `traffic`, `replay`, `intercept`, `project`, `scope`, `matchreplace`, `middleware`, `converter`, `organizer`, `flows`, `intruder`, `collaborator` subcommands talking to the local REST API. Output is terse text by default; `--json` is explicit. Every mutation is reflected live in the running UI over the same WebSocket the browser uses. Add new agent workflows here first, not as MCP tools.

Intruder and Collaborator are implemented twice on purpose: `internal/intruder`/`internal/collaborator` back the REST API/CLI, while `internal/mcp/intruder.go`/`internal/mcp/collaborator_tools.go` back the legacy MCP tools of the same name. They were intentionally **not** unified — keeping legacy MCP untouched was a deliberate risk/scope tradeoff, not an oversight. Do not merge them without checking with the user first.

## Legacy MCP server notes

MCP is opt-in: start it with `pandorabox serve --enable-mcp`. `github.com/mark3labs/mcp-go` API: use positional `server.NewSSEServer(s.mcp, baseURLString)` — there is no `server.WithBaseURL(...)` option in this version.

## Docs

- `wiki/architecture.md` — system architecture, Go package map, data flow, key technical decisions
- `wiki/api.md` — complete REST API + WebSocket event reference
- `wiki/cli.md` — compact CLI reference for agents
- `wiki/mcp.md` — legacy MCP compatibility notes
- `wiki/development.md` — dev workflow, project structure, Zustand stores
- `wiki/database.md` — SQLite schema reference
