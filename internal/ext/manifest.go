// SPDX-License-Identifier: Apache-2.0

// Package ext is PandoraBox's extension/plugin runtime: a capability-gated WASM
// sandbox (Phase H). An extension is a WASI module plus a manifest; the proxy
// runs it on request/response hooks. The module has NO ambient authority — no
// filesystem, no network, no environment — except what its manifest's
// permissions explicitly grant, enforced by the host (wazero).
//
// ABI (deliberately GC-safe and language-agnostic): the host writes one JSON
// Packet to the module's stdin, runs it, and reads one JSON Decision from its
// stdout. Anything on stderr is surfaced as a console log line. No shared linear
// memory is exchanged, so extensions can be authored in any language that
// targets WASI (the bundled examples are Go, built with GOOS=wasip1).
package ext

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
)

// Hook names an extension entry point.
type Hook string

const (
	HookOnRequest  Hook = "on_request"
	HookOnResponse Hook = "on_response"
)

// Permission is a capability a manifest may request. Absent a grant, the host
// denies the corresponding authority. (Network is never available under WASI
// preview1, so it cannot be granted at all — extensions are offline by
// construction.)
type Permission string

const (
	// PermClock lets the module read wall-clock time / use time-based APIs.
	PermClock Permission = "clock"
	// PermRandom lets the module read a non-deterministic random source.
	PermRandom Permission = "random"
)

// Manifest describes one extension, loaded from pandorabox-ext.json beside its
// .wasm file.
type Manifest struct {
	ID          string       `json:"id"`
	Name        string       `json:"name"`
	Version     string       `json:"version"`
	Description string       `json:"description,omitempty"`
	Hooks       []Hook       `json:"hooks"`
	Permissions []Permission `json:"permissions,omitempty"`
	Wasm        string       `json:"wasm"`        // .wasm filename, relative to the manifest
	TimeoutMs   int          `json:"timeout_ms"`  // per-invocation wall-clock cap; 0 → default
	Enabled     bool         `json:"enabled"`     // persisted enable state

	dir string // directory the manifest was loaded from (not serialized)
}

func (m *Manifest) hasHook(h Hook) bool {
	for _, x := range m.Hooks {
		if x == h {
			return true
		}
	}
	return false
}

func (m *Manifest) hasPermission(p Permission) bool {
	for _, x := range m.Permissions {
		if x == p {
			return true
		}
	}
	return false
}

func (m *Manifest) wasmPath() string { return filepath.Join(m.dir, m.Wasm) }

// loadManifest reads and validates one pandorabox-ext.json.
func loadManifest(path string) (*Manifest, error) {
	data, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	var m Manifest
	if err := json.Unmarshal(data, &m); err != nil {
		return nil, fmt.Errorf("parse manifest: %w", err)
	}
	if strings.TrimSpace(m.ID) == "" {
		return nil, fmt.Errorf("manifest %s: id is required", path)
	}
	if strings.TrimSpace(m.Wasm) == "" {
		return nil, fmt.Errorf("manifest %s: wasm is required", path)
	}
	if len(m.Hooks) == 0 {
		return nil, fmt.Errorf("manifest %s: at least one hook is required", path)
	}
	// Reject a wasm path that escapes the extension directory.
	if strings.Contains(m.Wasm, "..") || filepath.IsAbs(m.Wasm) {
		return nil, fmt.Errorf("manifest %s: wasm must be a relative filename", path)
	}
	m.dir = filepath.Dir(path)
	return &m, nil
}
