# PandoraBox — Structural Improvements Plan (v2.x)

Precise, phased plan to implement the seven structural changes. Each phase is
independently shippable and ordered by dependency. Grounded in the current code.

## Ground truths (verified)
- Stored `requests.body` / `responses.body` hold the **wire body** (as received;
  compression intact). Decompression is transient (`bodydecode.Decode` → transform
  → `bodydecode.Encode`) in `internal/proxy/transport.go`. → `raw` is **reconstructable**
  from headers + stored body, so the `raw` column can be dropped.
- Bodies are buffered fully: `io.ReadAll(req.Body)` / `io.ReadAll(resp.Body)` at
  `transport.go:56,80,180,265,476,634` and `upstream.go:120`.
- `ListRequests` (`internal/storage/requests.go:145-152, 224-232, 307-315`) SELECTs
  `r.body` and `resp.body` for every row — the list is **not** lean.
- WS events carry full objects: `request.captured` Data = full `storage.Request`
  (incl. `raw`); `response.received` Data = full `storage.Response`
  (`transport.go:171,319,320`). Envelope: `{type, data}` (`internal/api/ws.go`).
- Migrations: idempotent steps in `storage.migrate()` using `columnExists`,
  `ALTER TABLE`, `CREATE TABLE IF NOT EXISTS`, and table-rebuild (see
  `migrateReplaysInline`). No `user_version`. New work follows this pattern.
- Frontend store already trimmed: `ui/src/store/proxy.ts` strips `raw`, caps
  requests (2000) and WS frames (4000). Inspector re-fetches full detail by id
  (`RequestInspector.tsx:134`).

## Cross-cutting rules
- **Runtime contract**: any REST/WS shape change must be matched in
  `ui/src/api/client.ts`, `ui/src/hooks/useWebSocket.ts`, `ui/src/store/proxy.ts`,
  then rebuilt with `make build` and the sidecar re-installed into
  `/Applications/PandoraBox.app/Contents/Resources/pandorabox` (re-sign the bundle).
- **CLI/agent**: `internal/agentcli` uses REST only. Keep `traffic get <id>`
  body-bearing; list stays metadata (it already fetches detail by id).
- **Back-compat**: existing project `.db` files must migrate in place. Every
  migration is idempotent and guarded by `columnExists` / `IF NOT EXISTS`.
- **egui client** (`desktop/`) is not shipped; update only if revived.
- Keep `go test ./...` and `go vet ./...` green after each phase.

---

## Phase A — Out-of-row, content-addressed, deduplicated body storage
Goal: bound `.db` size; dedupe repeated resources; make metadata scans cheap.

Files: `internal/storage/db.go`, `internal/storage/models.go`,
`internal/storage/requests.go`, `internal/storage/replays.go`,
`internal/proxy/transport.go` (save paths).

Schema (new + migrated):
```sql
CREATE TABLE IF NOT EXISTS blobs (
    hash TEXT PRIMARY KEY,   -- sha256 hex of the wire body bytes
    data BLOB NOT NULL,
    size INTEGER NOT NULL
);
-- requests/responses: add nullable hash column, keep old body for migration window
ALTER TABLE requests  ADD COLUMN body_hash TEXT;   -- guarded by columnExists
ALTER TABLE responses ADD COLUMN body_hash TEXT;
```
Changes:
1. Add `blobs` helpers in a new `internal/storage/blobs.go`:
   - `putBlob(tx, data []byte) (hash string, err)` → `sha256` hex; `INSERT OR IGNORE`.
   - `getBlob(hash) ([]byte, error)`.
   - `gcBlobs(tx)` → `DELETE FROM blobs WHERE hash NOT IN
     (SELECT body_hash FROM requests UNION SELECT body_hash FROM responses
      UNION SELECT req_body_hash ... FROM replays)`.
2. On save (`SaveRequest`/`SaveResponse` and the replay save path): compute hash,
   `putBlob`, store `body_hash`; stop writing `body`/`raw` columns.
3. On read (`GetRequest`/`GetResponse`): `getBlob(body_hash)` → populate
   `Request.Body` / `Response.Body` as today. Reconstruct `Raw` on demand:
   new `func (r *Request) WireBytes()` = request-line + headers + CRLF + body;
   same for responses. Drop the `raw` columns after the migration window.
4. `DeleteRequest` / `clearRequests` / retention: call `gcBlobs` (or refcount).

Migration (idempotent, in `migrate()` as "v5"):
- `CREATE TABLE IF NOT EXISTS blobs`; add `body_hash` columns if missing.
- Backfill once (guard: `body_hash IS NULL AND body IS NOT NULL`): for each row,
  `putBlob(body)` and set `body_hash`. Do it in batched transactions.
- Keep `body`/`raw` columns one release for rollback; drop them in a later
  table-rebuild ("v6") once backfill is proven.

Risks: backfill time on large existing DBs (batch + progress log). Hash cost per
save (sha256 of wire bytes — cheap vs I/O). Verify dedupe with a repeated-asset
test.

Verify: open an old project → bodies still render; `SELECT count(*) FROM blobs`
< number of responses when assets repeat; inspector shows correct body + raw.

---

## Phase B — Metadata-only list + lean real-time events (the keystone payoff)
Goal: backend RAM, WS/HTTP payloads, and frontend memory scale with request
*count*, not *volume*.

Files: `internal/storage/requests.go`, `internal/api/traffic.go`,
`internal/proxy/transport.go`, `internal/api/ws.go` (or a new lean DTO),
`ui/src/hooks/useWebSocket.ts`, `ui/src/store/proxy.ts`, `ui/src/api/client.ts`.

Backend:
1. `ListRequests`: drop `r.body`, `resp.body`, `resp.headers`(optional) from the
   SELECT; return a `RequestMeta` (id, method, scheme, host, path, query, status,
   duration, size, tags, timestamp, user_id, has_body flags). Add a typed
   `RequestMeta` struct in `models.go`.
2. `GET /api/requests` returns `RequestMeta[]` (+ `total`). `GET /api/requests/{id}`
   stays full (bodies via Phase A).
3. WS: publish **lean** events. Define `events.RequestMetaData` /
   `events.ResponseMetaData` (no `body`/`raw`). Change the publishes at
   `transport.go:171,319,320` to send metadata. Bodies are fetched by id when a
   row is opened.

Frontend:
4. `client.ts`: `listRequests` type → `RequestMeta[]`. Add `getRequest(id)` (exists).
5. `useWebSocket.ts`: map lean events into the store (metadata only).
6. `store/proxy.ts`: `Request` list items become metadata; `stripHeavy` becomes a
   no-op/removed (events are already lean). Inspector already fetches detail by id.
7. Client-side body search (`requestFilters.ts`): since bodies are no longer in the
   list, route "search in body" through the backend (`/requests/grep` or Phase E
   FTS). Keep host/path/header/status filters client-side (metadata present).

Risks: client-side body search changes from instant to server-backed — acceptable,
and faster at scale. Confirm `agentcli traffic list` / `--json` consumers only use
metadata (they fetch detail by id for bodies).

Verify: proxy heavy traffic; `GET /api/requests` payload is small; History table
unchanged; opening a row still shows full body; backend RSS flat during listing.

---

## Phase C — Streaming proxy (stop full-buffering)
Goal: fix large downloads / media / SSE; remove memory spikes on big bodies.

Files: `internal/proxy/transport.go`, `internal/proxy/upstream.go`,
`internal/proxy/middleware.go`, `internal/config` (new limits).

Changes:
1. Decide per response whether a body transform applies (any enabled match-replace
   `res-body` rule, response middleware, or flow). Helper:
   `needsBodyTransform(resp) bool`.
2. If **no** transform and the body is large/streaming (chunked, SSE,
   `Content-Length` > `MaxBufferBytes`, or `text/event-stream`):
   - Pipe upstream→client with `io.Copy` while teeing to storage via
     `io.TeeReader`, capped at `MaxStoreBytes` (store first N bytes + a
     `truncated=true` marker; keep streaming the rest to the client).
3. If a transform applies: buffer as today (transforms need the whole body), but
   still cap stored bytes at `MaxStoreBytes`.
4. Config: add `MaxBufferBytes` (e.g. 8 MiB) and `MaxStoreBytes` (e.g. 2 MiB) with
   flags/project settings; surface in Settings.
5. Replace `io.ReadAll` request-body reads similarly for large uploads.

Risks: ordering — do NOT change the CONNECT-tunnel lifetime rules (`continue` vs
`return`) or hop-by-hop stripping (see CLAUDE.md). Keep `ContentLength` /
`TransferEncoding` framing correct when streaming (use chunked to client when the
length is unknown).

Verify: download a 500 MB file through the proxy → constant memory; an SSE endpoint
streams live; a transformed small JSON still rewrites correctly; existing
`proxy` tests stay green.

---

## Phase D — Bounded growth (retention + reclaim)
Goal: projects stay small; deletes free disk.

Files: `internal/storage/db.go`, `internal/storage/requests.go`,
`internal/storage/websocket.go`, `internal/project` (settings),
`internal/api/proxy_ctrl.go` (expose settings), Settings UI.

Changes:
1. `PRAGMA auto_vacuum=INCREMENTAL` set at create; periodic
   `PRAGMA incremental_vacuum` on a timer or after bulk deletes.
2. Retention policy per project: `MaxRequests` and/or `MaxAgeHours`
   (project.json). A background sweeper deletes oldest beyond the cap, then
   `gcBlobs` (Phase A) and incremental_vacuum.
3. Cap `websocket_frames` per session on disk (keep last N; delete older).
4. Expose retention in Settings; default e.g. 50k requests / unlimited age.

Risks: don't evict requests referenced by Organizer/Replay (join-guard the delete).

Verify: set `MaxRequests=1000`, flood traffic → row count caps, `.db` size
stabilizes, organized/replayed items survive.

---

## Phase E — Query scale: keyset pagination + FTS5 search
Goal: fast lists and body search on large projects.

Files: `internal/storage/requests.go`, `internal/storage/db.go`,
`internal/api/traffic.go`, `internal/api/grep.go`, `ui/src/hooks/useRequests.ts`,
`ui/src/lib/requestFilters.ts`.

Changes:
1. Keyset pagination: add `?before_id=` to `GET /api/requests`
   (`WHERE id < ? ORDER BY id DESC LIMIT ?`). Keep `offset` for back-compat but
   prefer keyset in the UI's infinite scroll.
2. FTS5: `CREATE VIRTUAL TABLE requests_fts USING fts5(...)` indexing decoded
   body + headers (store decoded text; triggers or explicit upsert on save).
   Confirm `modernc.org/sqlite` FTS5 build tag is enabled; add if needed.
3. `/requests/grep` (and the "search in body" filter from Phase B) query FTS5
   (`MATCH`) instead of `LIKE` scans.

Risks: FTS index doubles text storage — index decoded text, cap large bodies,
and make it optional per project. Keep `LIKE` as a fallback when FTS5 absent.

Verify: 1M-row project → list page < 20 ms; body search returns in ms.

---

## Phase F — Frontend cold-start (code-splitting)
Goal: smaller initial bundle; faster webview start; lower first-load memory.

Files: `ui/src/App.tsx` (routes), page imports, `ui/vite.config.ts`.

Changes:
1. Convert route pages to `React.lazy` + `<Suspense>` so each page is a chunk.
2. Lazy-load heavy editors (CodeMirror + language modes) only when an editor
   mounts (inspector/replay/intruder).
3. `manualChunks` in Vite to split vendor (react, codemirror, xyflow) from app.
4. Target: initial JS < 400 KB gz (today one ~624 KB gz chunk).

Risks: a lazy chunk must not break the launcher/first paint. Keep the shell’s
first route (History) eagerly loaded.

Verify: `vite build` shows multiple chunks; webview first paint faster; no runtime
import errors.

---

## Phase G — Finish the webview shell + consolidate logic
Goal: full functional parity of the shell; one source of truth for logic.

Files: `shell/src/main.rs` (+ new `shell/src/bridge.rs`), `shell/Cargo.toml`.

Shell native bridge (wry `with_ipc_handler` + injected `window.electron` shim):
1. Inject a JS shim that forwards `openFolder`, `newFolder`, `getCliStatus`,
   `installCli`, `decodeBody` to Rust over `window.ipc.postMessage`, returning
   Promises keyed by a request id.
2. Rust handlers: native file dialogs via `rfd`; CLI PATH install ported from
   `ui/electron/main.cjs` (symlink + `osascript`/`pkexec`/PowerShell); body decode
   via backend `POST /api/decode` (or `flate2`/`brotli`/`zstd`).
3. Launcher: either inject the shim before load so `?launcher=1` works, or keep
   loading the main UI directly (backend opens last/temp project).

Consolidation (separate, optional):
4. Move client-only logic (`lib/intruderAttack.ts`, `lib/flowExecution.ts`,
   `lib/interactsh.ts`) behind existing backend endpoints where present
   (`/intruder/start`, `/replay`, `/flows/exec`, `/collaborator/*`). Do NOT merge
   the deliberate REST-vs-MCP Intruder/Collaborator duplication (CLAUDE.md) without
   explicit sign-off.

Risks: WKWebView IPC is async; the shim must serialize/queue correctly. Test the
privileged CLI-install path on each OS.

Verify: Open/New project dialogs work in the shell; CLI install works; compressed
bodies decode; no regressions in the served UI.

---

## Phase H — First-class extension / plugin API (long-term)
Goal: turn the proxy into a platform; the structural differentiator.

Files: new `internal/ext/` package; hooks in `internal/proxy` and
`internal/events`; API in `internal/api`; UI panels.

Design:
1. Define a stable hook contract: `on_request`, `on_response`, `on_ws_frame`,
   `on_intercept`, each receiving a typed, versioned packet and able to
   read/modify/drop. Build on the existing Python middleware runner.
2. Extension manifest (id, name, hooks, permissions, optional UI panel URL).
3. Loader + lifecycle (enable/disable/reload) persisted per project; sandbox the
   runtime (the Python path already exists; add resource/time limits).
4. Optional UI extension points: a registered panel served in an iframe/webview
   tab that talks to a scoped extension API.
5. Versioned API + capability gating so third-party code can’t exceed its grant.

Risks: large surface; security of third-party code (sandbox, permissions, resource
caps). Ship read-only hooks first, then mutation, then UI panels.

Verify: a sample extension that tags requests matching a rule and adds a panel;
enable/disable at runtime; no proxy slowdown when disabled.

---

## Suggested order & milestones
1. **A → B** together (storage + lean list/WS): the keystone; biggest win, also
   compounds the memory fix already shipped.
2. **C** (streaming): correctness + efficiency on large/streaming bodies.
3. **D** (retention) and **E** (keyset + FTS): scale.
4. **F** (code-split): cheap, user-visible startup win; can land anytime.
5. **G** (shell bridge): functional completeness of the shipped app.
6. **H** (extensions): the long-term platform bet; after internals are stable.

Each phase: implement → `go test ./...` / `go vet ./...` → `make build` →
reinstall sidecar → smoke-test the shell.
