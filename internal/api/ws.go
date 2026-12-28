// SPDX-License-Identifier: Apache-2.0
package api

import (
	"log/slog"
	"net/http"
	"net/url"
	"sync"

	"github.com/gorilla/websocket"
	"github.com/hamedsj5/pandorabox/internal/events"
	"github.com/hamedsj5/pandorabox/internal/storage"
)

// The /ws route is already Origin-checked and token-gated by middleware
// (originGuard + requireToken) before the upgrade. This CheckOrigin is a
// second layer: allow a missing Origin (non-browser clients) or a loopback
// Origin, and reject anything cross-site.
var upgrader = websocket.Upgrader{
	CheckOrigin: func(r *http.Request) bool {
		origin := r.Header.Get("Origin")
		if origin == "" {
			return true
		}
		u, err := url.Parse(origin)
		if err != nil {
			return false
		}
		return isLoopbackHost(u.Hostname())
	},
}

type Hub struct {
	bus     *events.Bus
	mu      sync.Mutex
	clients map[*websocket.Conn]struct{}
}

func NewHub(bus *events.Bus) *Hub {
	h := &Hub{
		bus:     bus,
		clients: make(map[*websocket.Conn]struct{}),
	}
	go h.run()
	return h
}

func (h *Hub) run() {
	sub := h.bus.Subscribe()
	defer h.bus.Unsubscribe(sub)

	for evt := range sub {
		h.broadcast(leanForBrowser(evt))
	}
}

// leanForBrowser strips the heavy fields from the two high-volume live-capture
// events before they go to browser clients. Every proxied request fires
// request.captured + response.received; carrying full response bodies (JS
// bundles, images, API payloads) to each connected UI made WS traffic and
// browser memory scale with payload *volume*.
//
// What is kept vs dropped mirrors the near-metadata list query:
//   - request:  keep body (small; the Repeater/Intruder/copy actions need it)
//     and headers; drop the raw wire-bytes duplicate.
//   - response: drop body and raw (the hog); keep headers (content-type filter
//     and res.header search rely on them). The inspector re-fetches the full
//     response by id when a row is opened.
//
// The event on the bus is left untouched, so team-sync (which also subscribes)
// still relays full request bodies to teammates. Replay events are deliberately
// NOT leaned: they are user-initiated, low-volume, and the Repeater renders
// their bodies directly from the event.
func leanForBrowser(evt events.Event) events.Event {
	switch evt.Type {
	case events.EventRequestCaptured:
		if r, ok := evt.Data.(*storage.Request); ok && r != nil {
			evt.Data = leanRequest(r)
		}
	case events.EventResponseReceived:
		if resp, ok := evt.Data.(*storage.Response); ok && resp != nil {
			evt.Data = leanResponse(resp)
		}
	}
	return evt
}

func leanRequest(r *storage.Request) *storage.Request {
	c := *r
	c.Raw = nil // keep Body + Headers; drop the raw duplicate
	if r.Response != nil {
		c.Response = leanResponse(r.Response)
	}
	return &c
}

func leanResponse(resp *storage.Response) *storage.Response {
	c := *resp
	c.Body = nil // keep Headers; drop body + raw
	c.Raw = nil
	return &c
}

func (h *Hub) broadcast(evt events.Event) {
	h.mu.Lock()
	defer h.mu.Unlock()
	for conn := range h.clients {
		if err := conn.WriteJSON(evt); err != nil {
			conn.Close()
			delete(h.clients, conn)
		}
	}
}

func (h *Hub) ServeWS(w http.ResponseWriter, r *http.Request) {
	conn, err := upgrader.Upgrade(w, r, nil)
	if err != nil {
		slog.Error("WS upgrade", "err", err)
		return
	}

	h.mu.Lock()
	h.clients[conn] = struct{}{}
	h.mu.Unlock()

	// Keep alive - read and discard
	for {
		if _, _, err := conn.ReadMessage(); err != nil {
			break
		}
	}

	h.mu.Lock()
	delete(h.clients, conn)
	h.mu.Unlock()
	conn.Close()
}
