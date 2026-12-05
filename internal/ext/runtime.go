// SPDX-License-Identifier: Apache-2.0
package ext

import (
	"bytes"
	"context"
	"fmt"
	"time"

	"github.com/tetratelabs/wazero"
	"github.com/tetratelabs/wazero/imports/wasi_snapshot_preview1"
)

// Packet is the JSON written to an extension's stdin for a hook invocation.
type Packet struct {
	Hook    Hook                `json:"hook"`
	Method  string              `json:"method"`
	URL     string              `json:"url"`
	Status  int                 `json:"status,omitempty"` // response hooks only
	Headers map[string][]string `json:"headers"`
	BodyB64 string              `json:"body_b64"`
}

// Decision is the JSON an extension writes to stdout. An empty/absent action,
// or any parse failure, is treated as "pass" so a broken extension can never
// silently alter or drop traffic.
type Decision struct {
	Action  string              `json:"action"` // "pass" | "modify" | "drop"
	Method  string              `json:"method,omitempty"`
	URL     string              `json:"url,omitempty"`
	Status  int                 `json:"status,omitempty"`
	Headers map[string][]string `json:"headers,omitempty"`
	BodyB64 *string             `json:"body_b64,omitempty"`
}

const defaultTimeout = 2 * time.Second

// runtime owns the shared wazero runtime and WASI host functions. One per
// Manager; safe for concurrent instantiation.
type runtime struct {
	rt wazero.Runtime
}

func newRuntime(ctx context.Context) *runtime {
	// Interpreter mode keeps startup cheap and avoids writing a JIT cache to
	// disk; extensions are small and run per-request, not in tight loops.
	rt := wazero.NewRuntimeWithConfig(ctx, wazero.NewRuntimeConfigInterpreter())
	wasi_snapshot_preview1.MustInstantiate(ctx, rt)
	return &runtime{rt: rt}
}

func (r *runtime) close(ctx context.Context) { _ = r.rt.Close(ctx) }

// compiled wraps a compiled module so the Manager can instantiate it per call.
type compiled struct {
	mod wazero.CompiledModule
}

func (r *runtime) compile(ctx context.Context, wasm []byte) (*compiled, error) {
	m, err := r.rt.CompileModule(ctx, wasm)
	if err != nil {
		return nil, err
	}
	return &compiled{mod: m}, nil
}

// run instantiates the module fresh, feeds packet on stdin, runs it to
// completion under the manifest's timeout, and returns the parsed Decision plus
// whatever it wrote to stderr (surfaced as a log). A fresh instance per call
// means no state leaks between requests — each invocation is a pristine sandbox.
//
// Capability gating: the module starts with NO filesystem mounts, NO environment
// and NO args. Wall-clock and randomness are only wired in when the manifest
// grants PermClock / PermRandom; otherwise reads of them fault or return a fixed
// value, so an extension cannot use them to exfiltrate or fingerprint without a
// declared permission. WASI preview1 exposes no sockets, so network access is
// impossible regardless of permissions.
func (r *runtime) run(ctx context.Context, c *compiled, m *Manifest, packet []byte) (*Decision, string, error) {
	timeout := defaultTimeout
	if m.TimeoutMs > 0 {
		timeout = time.Duration(m.TimeoutMs) * time.Millisecond
	}
	ctx, cancel := context.WithTimeout(ctx, timeout)
	defer cancel()

	var stdout, stderr bytes.Buffer
	cfg := wazero.NewModuleConfig().
		WithStdin(bytes.NewReader(packet)).
		WithStdout(&stdout).
		WithStderr(&stderr).
		WithName("") // anonymous: allows repeated instantiation of one compiled module

	if m.hasPermission(PermClock) {
		cfg = cfg.WithSysWalltime().WithSysNanotime().WithSysNanosleep()
	}
	if m.hasPermission(PermRandom) {
		cfg = cfg.WithRandSource(cryptoRand{})
	}

	// InstantiateModule runs the WASI _start entry to completion.
	mod, err := r.rt.InstantiateModule(ctx, c.mod, cfg)
	if mod != nil {
		_ = mod.Close(ctx)
	}
	if err != nil {
		// A non-zero exit code is reported as an error by wazero; treat the
		// extension as having failed (pass-through) but surface its stderr.
		return nil, stderr.String(), fmt.Errorf("extension %s: %w", m.ID, err)
	}

	dec := parseDecision(stdout.Bytes())
	return dec, stderr.String(), nil
}
