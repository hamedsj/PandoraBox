// SPDX-License-Identifier: Apache-2.0
package ext

import (
	"context"
	"os"
	"path/filepath"
	"testing"
)

// copyExampleTagger copies the committed example extension into a temp dir so
// the test can enable it (which persists to disk) without touching the repo copy.
func copyExampleTagger(t *testing.T) string {
	t.Helper()
	src := filepath.Join("..", "..", "extensions", "examples", "tagger")
	wasm, err := os.ReadFile(filepath.Join(src, "tagger.wasm"))
	if err != nil {
		t.Skipf("example wasm not built (%v); run: cd extensions/examples/tagger && GOOS=wasip1 GOARCH=wasm go build -o tagger.wasm .", err)
	}
	manifest, err := os.ReadFile(filepath.Join(src, "pandorabox-ext.json"))
	if err != nil {
		t.Fatal(err)
	}
	dir := t.TempDir()
	extDir := filepath.Join(dir, "tagger")
	if err := os.MkdirAll(extDir, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(extDir, "tagger.wasm"), wasm, 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(extDir, "pandorabox-ext.json"), manifest, 0o644); err != nil {
		t.Fatal(err)
	}
	return dir
}

func TestExtensionModifyAndDrop(t *testing.T) {
	dir := copyExampleTagger(t)
	mgr := NewManager(nil)
	defer mgr.Close()

	if err := mgr.LoadDir(dir); err != nil {
		t.Fatal(err)
	}
	if got := mgr.List(); len(got) != 1 || got[0].ID != "tagger" {
		t.Fatalf("expected tagger loaded, got %+v", got)
	}

	// Disabled by default: no active request hook.
	if mgr.HasRequestHook() {
		t.Fatal("hook should be inactive while disabled")
	}
	if err := mgr.SetEnabled("tagger", true); err != nil {
		t.Fatal(err)
	}
	if !mgr.HasRequestHook() {
		t.Fatal("hook should be active after enable")
	}

	ctx := context.Background()

	// modify: a normal request is tagged.
	out, dropped := mgr.Run(ctx, Packet{Hook: HookOnRequest, Method: "GET", URL: "https://example.test/ok", Headers: map[string][]string{}})
	if dropped {
		t.Fatal("normal request must not be dropped")
	}
	if got := out.Headers["X-Pandora-Tag"]; len(got) != 1 || got[0] != "tagger" {
		t.Fatalf("expected X-Pandora-Tag header, got %+v", out.Headers)
	}

	// drop: a blocked URL is dropped.
	_, dropped = mgr.Run(ctx, Packet{Hook: HookOnRequest, Method: "GET", URL: "https://example.test/blockme", Headers: map[string][]string{}})
	if !dropped {
		t.Fatal("URL containing 'blockme' must be dropped")
	}

	// response hook is not registered → pass-through, no drop.
	_, dropped = mgr.Run(ctx, Packet{Hook: HookOnResponse, Status: 200, URL: "https://example.test/ok", Headers: map[string][]string{}})
	if dropped {
		t.Fatal("unregistered hook must pass through")
	}
}

func TestManifestRejectsEscapingWasmPath(t *testing.T) {
	dir := t.TempDir()
	extDir := filepath.Join(dir, "bad")
	os.MkdirAll(extDir, 0o755)
	os.WriteFile(filepath.Join(extDir, "pandorabox-ext.json"), []byte(`{"id":"bad","wasm":"../../etc/x.wasm","hooks":["on_request"]}`), 0o644)
	if _, err := loadManifest(filepath.Join(extDir, "pandorabox-ext.json")); err == nil {
		t.Fatal("manifest with escaping wasm path must be rejected")
	}
}
