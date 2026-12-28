# Changelog

All notable changes to PandoraBox will be documented in this file.

The format is based on Keep a Changelog, and this project follows semantic
versioning for public releases.

## [2.0.1] - 2026-12-28

### Security

- **Fixed a critical unauthenticated-RCE / data-exposure surface (CWE-306 / CWE-94 / CWE-942).** The API and proxy previously bound to all network interfaces with no authentication and a wildcard `Access-Control-Allow-Origin: *`, while `/api/flows/exec` runs caller-supplied Python — so anyone who could reach the port, or any web page the user opened, could run code as the user and read all captured traffic (session cookies, tokens, credentials). Hardened:
  - **Bind to `127.0.0.1` by default.** The API and proxy no longer listen on the network; a new `--listen <host>` flag (e.g. `--listen 0.0.0.0`) opts into network exposure for remote/mobile testing.
  - **Per-launch API token.** A random secret is generated at startup (written to `~/.pandorabox/api-token`, mode 0600) and required on every `/api` and `/ws` request. The served UI gets it injected into `index.html`; the CLI reads it from the token file.
  - **Strict CORS + Origin/Host checks.** The wildcard CORS header is gone (only the UI's own loopback origin is reflected); cross-origin requests and non-local `Host` headers (DNS-rebinding) are rejected on `/api` and `/ws`, and the WebSocket upgrader enforces the same.
  - An unauthenticated `GET /healthz` is added for readiness probes.
  - **No fix needed by users beyond updating** — the desktop apps and CLI handle the token automatically.

## [2.0.0] - 2026-12-09

### Changed

- **New native desktop app (Rust webview shell).** Electron/Chromium is replaced by a tiny native shell (`shell/`, wry + tao, ~4 MB) that renders the *same* React UI inside the OS-native webview (WKWebView / WebView2 / WebKitGTK) and runs the existing Go binary as a sidecar over the same REST + WebSocket API. Far lower RAM/CPU and a much smaller download than Electron, with no bundled Chromium; the Go proxy/API/storage backend is unchanged. The window is frameless with a custom macOS-style title bar — traffic-light controls (top-left), a draggable header, and rounded corners (transparent window).
- **Project launcher.** The app opens to a small, frameless project chooser: recent projects (with remove-from-recent, which keeps files on disk), Open…/New… via native folder dialogs, and a **Proxy Port** field pre-filled from the selected project. Choosing a project switches the running backend to it and grows the window to the full app.
- **Extensions are global.** The WASM extension sandbox now loads once at startup from a single shared `~/.pandorabox/extensions/` folder, shared across every project (no longer per-project), with enable state persisted globally.
- **Content-addressed body storage (Phase A).** Request/response bodies and raw wire bytes now live in a deduplicated `blobs` table keyed by their SHA-256, instead of inline in each row. An asset fetched many times — or a request replayed repeatedly — is stored once, so project `.db` size grows with *distinct* payloads, not total traffic. Existing projects migrate in place (idempotent "v5" backfill); deletes reclaim orphaned blobs.
- **Metadata-first traffic list + lean live events (Phase B).** `GET /api/requests` and the `request.captured` / `response.received` WebSocket events no longer carry response bodies or the raw wire-bytes duplicate — the History table renders from metadata (+ request body and headers), and the inspector re-fetches the full response by id when a row is opened. In-memory use in the UI now scales with request *count*, not payload volume, fixing the long-session RAM growth. `res.body` search is served by the backend `/requests/grep` endpoint, so it now covers the whole project rather than only the loaded window.
- **Streaming proxy for large and open-ended responses (Phase C).** When no body transform is configured (no match-replace rules, no middleware, no response intercept), a response declared larger than 8 MiB — or any Server-Sent Events (`text/event-stream`) stream — is now piped straight to the client instead of being buffered whole in memory, with up to 5 MiB teed to storage. Big downloads use constant memory instead of a full-size spike, and SSE endpoints stream live instead of hanging. All other responses keep the exact buffered path, so normal traffic and framing are unchanged.
- **Bounded project growth (Phase D).** New projects use `auto_vacuum=INCREMENTAL`. A throttled sweeper trims loose history to a cap (default 50,000 rows; Organizer-saved requests are never evicted), caps WebSocket frames per session, and reclaims freed pages — so a long capture session no longer grows the `.db` without bound. New storage methods: `EnforceRetention`, `EnforceWSFrameCap`, `IncrementalVacuum`, `Compact`.
- **Keyset pagination for the traffic list (Phase E).** `GET /api/requests` accepts `before_id` (`WHERE id < ? ORDER BY id DESC`) for O(1) paging that doesn't slow down on deep pages. The History loader now fetches the most-recent slice newest-first via keyset instead of walking every page with `OFFSET`, so opening a large project is faster and bounds initial memory.
- **Frontend code-splitting (Phase F).** Routes are lazy-loaded (History stays eager for first paint) and heavy vendors — the CodeMirror editor, the flow-graph library, React, TanStack — are split into separate cacheable chunks. The former single ~624 KB-gz bundle no longer loads up front: the editor (~110 KB gz) and flow graph (~39 KB gz) load only when a view needs them, shrinking cold-start download and webview memory.
- **Native bridge for the webview shell (Phase G).** The Rust shell now injects a `window.electron` shim and handles it over wry IPC, restoring the native integrations the real UI expects: native folder pickers for Open/New/Save-As project (via the platform helper — `osascript` / `zenity` / PowerShell, no heavy dialog dependency) and CLI-PATH install (`/usr/local/bin/pandorabox` symlink, with an admin-auth fallback). Body decoding keeps using the backend `/api/decode` endpoint.

### Added

- **Sandboxed WASM extension/plugin runtime (Phase H).** PandoraBox can now load extensions from `~/.pandorabox/extensions/`: each is a WASI module + a `pandorabox-ext.json` manifest, run in a capability-gated [wazero](https://wazero.io) sandbox with **no filesystem, network, or environment access** unless the manifest requests `clock`/`random` (network is never grantable under WASI). Extensions hook `on_request` / `on_response` and can inspect, modify, or drop traffic; a broken, slow (timeout), or crashing extension always falls back to pass-through. The ABI is simple stdio JSON (one packet in, one decision out), so extensions can be written in any WASI language — a Go example lives in `extensions/examples/tagger`. Manage them in **Settings → Extensions** or via `GET/POST /api/extensions…`. New package `internal/ext`; docs in `extensions/README.md`.

### Fixed

- **Proxy started on the wrong port.** Opening a project (from the launcher or the project switcher) now rebinds the proxy to that project's configured port; previously it stayed on the backend's startup port (8080) until you changed it in Settings.
- **UI polish for the native shell.** The Settings tab bar scrolls in a single row with chevron arrows instead of overflowing; horizontal overscroll rubber-banding is disabled; and the frameless window renders with rounded corners and macOS traffic-light controls.

## [1.4.1] - 2026-08-17

### Added

- **Body search across traffic** — `pandorabox traffic search <term> [--in request|response|both] [--regex] [--content-type ...]` greps decoded request/response bodies server-side and returns matching requests with a snippet.
- **Save a body to a file** — `pandorabox traffic get <id> --body response --save-to <file>` writes one body straight to disk. Bodies now auto-decompress by default (`--raw-body` for the raw wire bytes), and truncated output shows a trailing `… [truncated: showing X of Y]` marker (`--max-bytes 0` for no limit).
- **Export by content type** — `pandorabox sitemap export --content-type javascript …` filters exports (incl. the per-file mode) by response Content-Type.
- **Match & Replace dry-run** — `pandorabox matchreplace test <id>` evaluates every rule against a captured request and reports per rule whether it fires and why (match / no-match / disabled), with before/after.
- **Middleware dry-run** — `pandorabox middleware test --code-file <f> --request-id <id>` runs a script against a captured packet and surfaces the Python traceback, console output, and before/after.

### Changed

- **Transparent body decompression for middleware, Match & Replace, and Flows.** Response bodies are now decompressed (gzip/brotli/zstd/deflate) before `res-body` rules, Python middleware, and flow `process` steps see them, then re-compressed to the original `Content-Encoding` on the way out. Scripts read plaintext `packet.body` / `ctx.response.body` with no manual gzip handling. This also fixes `res-body` match & replace rules silently never matching compressed responses.

### Fixed

- **Replay could send a request without its body.** The outgoing replay request's body, `Content-Length`, and rewind source (`GetBody`) are now pinned to the actual bytes right before send, so a POST body is never dropped or mismatched (regression test added).

## [1.4.0] - 2026-07-27

### Added

- **Traffic export from the CLI.** `pandorabox sitemap export` bulk-exports captured requests/responses. Formats: `json`, `har`, and a new `files` mode that writes each response body to its own file (extension inferred from `Content-Type`). Flags: `--decode` (decompress gzip/brotli/zstd/deflate to text), `--skip-request` (responses only), `--no-response-headers`, plus `--host`/`--method`/`--search`/`--status-min`/`--status-max`/`--ids`/`--limit` filters. Backed by a new `GET /api/requests/export` endpoint.
- **CLI replay now reflects live in the UI.** `pandorabox replay send` results appear in the Repeater in real time, and a new `pandorabox replay queue <id>` adds a request to the UI's Repeater queue without sending it.
- **Full body syntax highlighting** for known content types — JSON, HTML/XML, JavaScript/TypeScript, CSS/SCSS, YAML, GraphQL, Markdown, and Python — consistent with the raw HTTP request/response view.

### Changed

- **New code editor.** Replaced the Monaco editor with CodeMirror across the app (request/response inspector, Replay, Intercept, middleware, notes). It renders native DOM text, so it inherits the app's font and selection, mounts instantly with no flash, follows the theme live, and no longer loads the editor from a CDN — the editor now works fully offline. The HTTP/response syntax highlighting is carried over unchanged.
- **Single-scroll inspectors.** Request/response inspection, Replay, Intruder results, and the GraphQL panel no longer nest an editor scrollbar inside the pane scroll — the pane is the single scroll container (the editor still virtualizes large bodies).
- **Editor typography tuned to the UI.** The editor now honors the dedicated *Editor Font Size* setting (which had no effect after the editor change), with a denser default size, tighter line-height, a more muted line-number gutter, and ligatures — so code sits in tune with the surrounding interface.

### Fixed

- `--decode` export now returns text bodies as decompressed UTF-8 and keeps binary payloads as base64 of the *decompressed* bytes, so `files` export writes correctly decoded content instead of still-compressed data.
- h2→h1 fallback now covers all major CDNs/WAFs (definitive Server-header and proprietary-header detection), not just Cloudflare, so requests that infra rejects over HTTP/2 are retried over HTTP/1.1.

## [1.3.0] - 2026-06-24

### Added

- The `pandorabox` CLI now covers every feature the app has, not just traffic/replay/intercept: `scope`, `matchreplace`, `middleware`, `converter`, `organizer`, `flows`, `intruder`, and `collaborator` command groups. See `wiki/cli.md` for the full reference.
- `flows run <id>` executes a flow's HTTP-request and Python-process steps in order, threading variables through exactly like the UI does.
- `intruder start/status/results/cancel` runs marker-driven fuzzing attacks (sniper/battering_ram/pitchfork/cluster_bomb) from the terminal, with live progress visible in the Intruder panel.
- `collaborator start/poll/stop/url` runs out-of-band (interactsh) sessions from the terminal, with interactions visible live in the Collaborator panel.
- Every CLI mutation is reflected live in the running UI over the same WebSocket the browser uses — no separate sync step.

### Fixed

- `project.updated` WebSocket events were missing the `converter` field entirely, which silently wiped the Converter page's stack list to empty on any unrelated project change (scope, match & replace, etc.) — from the browser or the CLI. Now included.

## [1.2.2] - 2026-06-24

### Changed

- Settings → **Agent CLI** now leads with **Terminal Command** and **Agent Skill** (the things most agents need first); legacy MCP access/status moved to the bottom of the tab.
- **Agent Skill** now has a copyable install prompt — paste it into Codex, Claude Code, or another coding agent so it clones the skill from the repo into `/tmp`, installs it, and cleans up after itself.

### Fixed

- The app icon's rounded-square background filled the entire canvas edge-to-edge, making it visibly larger than neighboring app icons in the Dock/taskbar. Rescaled to the standard ~80% live-area margin so it matches other apps' icon size.

## [1.2.1] - 2026-06-24

### Added

- Settings → **Agent CLI** now has an **Install Command** button that symlinks the bundled `pandorabox` binary onto your shell's `PATH` (`/usr/local/bin` on macOS/Linux, a `PATH` entry on Windows). Previously the CLI shipped inside the app bundle but wasn't reachable from a terminal after installing.

### Fixed

- The app icon (dock icon on macOS, taskbar icon on Windows, AppImage/deb icon on Linux) rendered with the logo far too small relative to the rounded-square background. Regenerated `icon.png`/`icon.icns`/`icon.ico` from the trimmed logo so the glyph fills the icon properly.

## [1.2.0] - 2026-06-24

### Added

- Compact, REST-backed agent CLI (`pandorabox status|traffic|replay|intercept|project`) — a low-token alternative to MCP for driving PandoraBox from Codex or any LLM agent. Output is terse text by default; pass `--json` for structured output.
- Repository skill at `skills/pandorabox-cli/` so Codex-style agents discover and prefer the CLI workflow automatically.
- `wiki/cli.md` documents the full command reference.
- Electron windows now set an explicit app identity (dock icon on macOS, taskbar icon + AppUserModelID on Windows).

### Changed

- The legacy MCP server is now opt-in: start it with `pandorabox serve --enable-mcp`. Settings → **Agent CLI** (formerly **MCP**) shows the compact CLI commands first, with legacy MCP endpoint/setup info still available underneath.

## [1.1.0] - 2026-06-06

### Added

- Separate **App Font Size** and **Editor Font Size** controls in Settings → Typography. App size scales all UI text (sidebar, tables, panels); editor size scales Monaco request/response editors independently. Both settings are persisted.
- App font size now takes effect immediately across the whole UI by setting the root element font size, making all Tailwind rem-based utilities scale correctly. Default app font size raised to 14 px.

### Fixed

- Sitemap tree is now collapsed by default on first load.
- Raw response packet in Replay and History no longer duplicates the status code (`HTTP/2.0 200 200 OK` → `HTTP/2.0 200 OK`). Root cause: Go's `resp.Status` includes the code; backend now stores only the reason phrase via `http.StatusText`.

---

## [1.0.0] - 2026-06-01

First public release.

### Added

- Programmable HTTP/HTTPS MITM proxy with intercept, replay, scope, sitemap,
  match-and-replace, Python middleware, flows, Intruder, Collaborator, and team
  synchronization.
- Electron and embedded web UI modes backed by the same Go binary.
- MCP server over streamable HTTP with legacy SSE compatibility, live generated
  tool documentation, and project-level MCP access controls.
- Request and response inspection with decoded body views, raw views, hex views,
  syntax highlighting, and WebSocket frame capture.
- Local SQLite project storage with importable project configuration files.
- Replay queue persists per project across reloads, with an HTTP/HTTPS scheme
  switch, a Cancel button for in-flight sends, and an editable raw-packet history.
- The launcher's recent-projects list has a per-entry remove control that drops a
  project from the list without deleting its files.

### Fixed

- Replay traffic is now stored self-contained and no longer leaks into History,
  the SiteMap, or request counts; existing projects are migrated and cleaned on
  first launch. Match-and-replace and middleware now apply to every replay, and
  concurrent replays no longer wedge the server.
- Replay responses now survive leaving and returning to the Replay page, and the
  back/forward arrows restore each sent packet together with the response it
  produced.
- The selection-to-Converter popup now tracks a changed selection and dismisses
  on deselect instead of leaving a stale popup, while staying open when you click
  into it.
- Closing the launcher before opening a project now quits the app instead of
  leaving it running with no visible window.
