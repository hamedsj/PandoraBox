# PandoraBox Extensions (WASM plugin runtime)

PandoraBox extensions are **sandboxed WASM modules** that hook into the proxy to
inspect, modify, or drop requests and responses. They run in a capability-gated
runtime ([wazero](https://wazero.io), pure-Go, no CGo) with **no ambient
authority** — no filesystem, no network, no environment — beyond what a manifest
explicitly requests. Under WASI preview1 there are no sockets at all, so an
extension is offline by construction.

## Where they live

Extensions are **global** — installed once and shared across every project.
They live in `~/.pandorabox/extensions/`:

```
~/.pandorabox/extensions/
  my-ext/
    pandorabox-ext.json
    my-ext.wasm
```

Enable state is global too (persisted in each manifest), so switching projects
does not change which extensions are active. Manage them in
**Settings → Extensions** (list, enable/disable, reload), or over REST:
`GET /api/extensions`, `POST /api/extensions/{id}/toggle`,
`POST /api/extensions/reload`.

## Manifest — `pandorabox-ext.json`

```json
{
  "id": "tagger",
  "name": "Request Tagger",
  "version": "1.0.0",
  "description": "Tags every request with X-Pandora-Tag.",
  "hooks": ["on_request", "on_response"],
  "permissions": [],
  "wasm": "tagger.wasm",
  "timeout_ms": 1000,
  "enabled": false
}
```

- `hooks`: `on_request` and/or `on_response`.
- `permissions`: `clock` (wall-clock time), `random` (CSPRNG). Omit for pure
  compute. Network is never grantable.
- `wasm`: the module filename (relative; may not escape the folder).
- `timeout_ms`: per-invocation wall-clock cap (default 2000).

## ABI — one JSON packet in, one JSON decision out

The host runs the module once per hook invocation and talks to it over **stdio**
(no shared linear memory, so any WASI language works and there are no GC
hazards):

- **stdin** — one `Packet` as JSON.
- **stdout** — one `Decision` as JSON (the last JSON line is used).
- **stderr** — free-form; surfaced in the Console panel as `[ext:<id>] …`.

Packet:

```json
{ "hook": "on_request", "method": "GET", "url": "https://h/p",
  "status": 0, "headers": { "Accept": ["*/*"] }, "body_b64": "" }
```

Decision:

```json
{ "action": "pass" }
{ "action": "modify", "method": "POST", "url": "…", "status": 200,
  "headers": { "X-Added": ["1"] }, "body_b64": "<base64>" }
{ "action": "drop" }
```

A missing/`pass` action, a parse failure, a timeout, or a non-zero exit all mean
**pass-through** — a broken extension can never silently alter or drop traffic.
Multiple enabled extensions run in id order, each feeding the next.

When any enabled extension has an `on_response` hook, the proxy buffers the
response (instead of streaming) so the extension can see the whole body.

## Building an extension (Go example)

See `examples/tagger/`. Any language that targets WASI works; the example is Go:

```sh
cd examples/tagger
GOOS=wasip1 GOARCH=wasm go build -o tagger.wasm .
```

Copy `tagger.wasm` + `pandorabox-ext.json` into `~/.pandorabox/extensions/tagger/`,
open **Settings → Extensions**, click **Reload**, and enable it.
