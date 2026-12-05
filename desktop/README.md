# PandoraBox Desktop (native Rust GUI) — v2.0

A native [egui](https://github.com/emilk/egui)/eframe desktop client that
replaces the Electron shell. It spawns the Go `pandorabox` binary as a sidecar
and talks to it over the same REST + WebSocket API the browser UI uses — so the
proxy/storage/CA backend is completely unchanged.

Why: Electron bundled Chromium + Node (~150–220 MB, high RAM). This binary is
~9 MB, with much lower memory use, and keeps Windows/Linux/macOS support.

## Layout

| File | Role |
|------|------|
| `src/main.rs` | eframe bootstrap; spawns + waits for the backend; SIGINT/SIGTERM cleanup |
| `src/backend.rs` | Locate/spawn/supervise the Go sidecar; kill-on-drop + signal handler |
| `src/tray.rs` | System tray icon + menu (Show / Open in Browser / Quit) |
| `src/api/models.rs` | serde structs mirroring `internal/storage/models.go` |
| `src/api/client.rs` | Blocking REST client (mirrors `ui/src/api/client.ts`) |
| `src/api/ws.rs` | WebSocket listener → UI channel (mirrors `useWebSocket.ts`) |
| `src/app.rs` | Root App: off-thread job system, WS event application, panels |
| `src/widgets.rs` | Shared: method/status colors, headers table, body viewer (Pretty/Raw/Hex) |
| `src/pages/*` | One `impl App` block per page |

## Concurrency model

Immediate-mode friendly: the UI thread owns all state. Background work runs via
`App::spawn(|client| …)`, whose worker returns a `Box<dyn FnOnce(&mut App)>`
mutation applied on the UI thread next frame. WebSocket events arrive on an mpsc
channel drained each frame. No `Mutex` on app state.

## Native integrations (replacing Electron IPC)

| Electron (`main.cjs`) | Rust |
|---|---|
| `startBackend` / `waitForBackend` | `backend::Backend` |
| `Tray` | `tray.rs` (`tray-icon`) |
| `body:decode` | backend `POST /api/decode` (or native crates) |
| CA download | `GET /api/ca/cert` → save to ~/Downloads |

## Build & run

```bash
# dev: build the Go binary (sidecar) then run the GUI
make rust-dev           # = make build + cargo run (in desktop/)

# release binary + sidecar beside it
make desktop-dist       # desktop/target/release/pandorabox-desktop (+ sidecar)

# macOS .app (needs: cargo install cargo-bundle)
make desktop-bundle-mac
```

Override the sidecar path with `PANDORABOX_BIN=/path/to/pandorabox`.

## Toolchain note

Pinned to Rust 1.84-compatible crate versions via the MSRV-aware resolver
(`resolver = "3"` + `rust-version`). Upgrading the toolchain to current stable
removes the need for version pins.

## Status (first native release)

Fully functional: History (+inspector), Intercept, Replay, Converter, Scope,
Match & Replace, Settings, Sitemap, tray, live traffic/console over WebSocket.
Functional-light (list/inspect + primary actions): Middleware, Organizer,
Collaborator, Intruder, Flows. Not yet ported: the middleware node-graph
editor, drag-drop organizer, full Intruder attack-config UI, team presence,
and the standalone project launcher window. Electron is kept until the native
app reaches visual parity on the user's machine.
