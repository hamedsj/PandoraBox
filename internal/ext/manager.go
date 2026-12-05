// SPDX-License-Identifier: Apache-2.0
package ext

import (
	"context"
	"crypto/rand"
	"encoding/json"
	"io"
	"log/slog"
	"os"
	"path/filepath"
	"sort"
	"sync"
)

// cryptoRand is the random source granted only when a manifest asks for it.
type cryptoRand struct{}

func (cryptoRand) Read(p []byte) (int, error) { return rand.Read(p) }

func parseDecision(stdout []byte) *Decision {
	// Be forgiving: take the last non-empty line as the decision JSON, so an
	// extension may print diagnostics before it. Unparseable → pass.
	d := &Decision{Action: "pass"}
	trimmed := trimLastJSON(stdout)
	if len(trimmed) == 0 {
		return d
	}
	var parsed Decision
	if err := json.Unmarshal(trimmed, &parsed); err != nil {
		return d
	}
	if parsed.Action == "" {
		parsed.Action = "pass"
	}
	return &parsed
}

func trimLastJSON(b []byte) []byte {
	// Return the last line that looks like a JSON object.
	start := len(b)
	for start > 0 && (b[start-1] == '\n' || b[start-1] == '\r' || b[start-1] == ' ') {
		start--
	}
	end := start
	for start > 0 && b[start-1] != '\n' {
		start--
	}
	line := b[start:end]
	return line
}

// loaded is one compiled, ready-to-run extension.
type loaded struct {
	manifest *Manifest
	compiled *compiled
}

// Manager loads extensions from a directory, compiles them once, and runs their
// hooks. It is safe for concurrent use by the proxy.
type Manager struct {
	mu   sync.RWMutex
	rt   *runtime
	dir  string
	exts map[string]*loaded // by id
	log  func(id, text string)
}

// NewManager creates a manager with its own wazero runtime. log, if non-nil, is
// called with any stderr an extension emits (wire it to the console event bus).
func NewManager(log func(id, text string)) *Manager {
	return &Manager{
		rt:   newRuntime(context.Background()),
		exts: make(map[string]*loaded),
		log:  log,
	}
}

// Close releases the runtime.
func (mgr *Manager) Close() { mgr.rt.close(context.Background()) }

// LoadDir discovers every <id>/pandorabox-ext.json under dir, compiles each
// extension, and replaces the current set. Enable state is read from each
// manifest's persisted "enabled" field. A bad extension is logged and skipped,
// never fatal.
func (mgr *Manager) LoadDir(dir string) error {
	entries, err := os.ReadDir(dir)
	if err != nil {
		if os.IsNotExist(err) {
			mgr.mu.Lock()
			mgr.dir, mgr.exts = dir, make(map[string]*loaded)
			mgr.mu.Unlock()
			return nil
		}
		return err
	}

	next := make(map[string]*loaded)
	ctx := context.Background()
	for _, e := range entries {
		if !e.IsDir() {
			continue
		}
		manifestPath := filepath.Join(dir, e.Name(), "pandorabox-ext.json")
		m, err := loadManifest(manifestPath)
		if err != nil {
			if !os.IsNotExist(err) {
				slog.Warn("extension: skipping", "path", manifestPath, "err", err)
			}
			continue
		}
		wasm, err := os.ReadFile(m.wasmPath())
		if err != nil {
			slog.Warn("extension: wasm unreadable", "id", m.ID, "err", err)
			continue
		}
		c, err := mgr.rt.compile(ctx, wasm)
		if err != nil {
			slog.Warn("extension: compile failed", "id", m.ID, "err", err)
			continue
		}
		next[m.ID] = &loaded{manifest: m, compiled: c}
	}

	mgr.mu.Lock()
	mgr.dir, mgr.exts = dir, next
	mgr.mu.Unlock()
	return nil
}

// List returns the manifests of all loaded extensions, id-sorted.
func (mgr *Manager) List() []Manifest {
	mgr.mu.RLock()
	defer mgr.mu.RUnlock()
	out := make([]Manifest, 0, len(mgr.exts))
	for _, l := range mgr.exts {
		out = append(out, *l.manifest)
	}
	sort.Slice(out, func(i, j int) bool { return out[i].ID < out[j].ID })
	return out
}

// SetEnabled toggles an extension and persists the state to its manifest.
func (mgr *Manager) SetEnabled(id string, enabled bool) error {
	mgr.mu.Lock()
	l, ok := mgr.exts[id]
	if !ok {
		mgr.mu.Unlock()
		return os.ErrNotExist
	}
	l.manifest.Enabled = enabled
	m := *l.manifest
	mgr.mu.Unlock()
	return persistEnabled(&m)
}

func persistEnabled(m *Manifest) error {
	path := filepath.Join(m.dir, "pandorabox-ext.json")
	data, err := os.ReadFile(path)
	if err != nil {
		return err
	}
	var raw map[string]json.RawMessage
	if err := json.Unmarshal(data, &raw); err != nil {
		return err
	}
	b, _ := json.Marshal(m.Enabled)
	raw["enabled"] = b
	out, err := json.MarshalIndent(raw, "", "  ")
	if err != nil {
		return err
	}
	return os.WriteFile(path, out, 0o644)
}

// hasEnabled reports whether any enabled extension registers the given hook.
// The proxy uses this to decide whether an extension stage is active (which, for
// a response hook, forces the buffered path so the body can be mutated).
func (mgr *Manager) hasEnabled(h Hook) bool {
	mgr.mu.RLock()
	defer mgr.mu.RUnlock()
	for _, l := range mgr.exts {
		if l.manifest.Enabled && l.manifest.hasHook(h) {
			return true
		}
	}
	return false
}

// HasRequestHook / HasResponseHook expose hasEnabled to the proxy.
func (mgr *Manager) HasRequestHook() bool  { return mgr.hasEnabled(HookOnRequest) }
func (mgr *Manager) HasResponseHook() bool { return mgr.hasEnabled(HookOnResponse) }

// Run invokes every enabled extension registered for the hook, in id order,
// threading the packet through each (one extension's modifications feed the
// next). It returns the final packet fields and whether the traffic was dropped.
func (mgr *Manager) Run(ctx context.Context, p Packet) (out Packet, dropped bool) {
	mgr.mu.RLock()
	var active []*loaded
	for _, l := range mgr.exts {
		if l.manifest.Enabled && l.manifest.hasHook(p.Hook) {
			active = append(active, l)
		}
	}
	mgr.mu.RUnlock()
	sort.Slice(active, func(i, j int) bool { return active[i].manifest.ID < active[j].manifest.ID })

	out = p
	for _, l := range active {
		body, _ := json.Marshal(out)
		dec, stderr, err := mgr.rt.run(ctx, l.compiled, l.manifest, body)
		if stderr != "" && mgr.log != nil {
			mgr.log(l.manifest.ID, stderr)
		}
		if err != nil {
			slog.Warn("extension run failed; passing through", "id", l.manifest.ID, "err", err)
			continue
		}
		switch dec.Action {
		case "drop":
			return out, true
		case "modify":
			applyDecision(&out, dec)
		}
	}
	return out, false
}

func applyDecision(p *Packet, d *Decision) {
	if d.Method != "" {
		p.Method = d.Method
	}
	if d.URL != "" {
		p.URL = d.URL
	}
	if d.Status != 0 {
		p.Status = d.Status
	}
	if d.Headers != nil {
		p.Headers = d.Headers
	}
	if d.BodyB64 != nil {
		p.BodyB64 = *d.BodyB64
	}
}

var _ io.Reader = cryptoRand{}
