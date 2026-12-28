// SPDX-License-Identifier: Apache-2.0
package api

import (
	"crypto/subtle"
	"net"
	"net/http"
	"strconv"
	"strings"
)

// PandoraBox is a security tool whose database holds captured credentials and
// which exposes a code-execution endpoint (flows/middleware). The HTTP API must
// therefore be treated as privileged. These middlewares enforce, in order:
//
//   - Host allow-list: the request's Host must name the local machine (blocks
//     DNS-rebinding, where a malicious site resolves its name to 127.0.0.1).
//   - CORS: only the UI's own loopback origins are reflected — never "*".
//   - Origin allow-list (on /api and /ws): a cross-origin browser request is
//     rejected outright (blocks drive-by requests from any web page).
//   - Token: every /api and /ws request must carry the per-launch secret. The
//     served UI gets it injected; the CLI reads it from ~/.pandorabox/api-token.
//
// Combined with binding to 127.0.0.1 by default, this closes the critical
// "unauthenticated, network-exposed RCE" surface.

func (s *Server) apiPortStr() string { return strconv.Itoa(s.cfg.APIPort) }

// allowedOrigins is the set of origins the real UI is served from.
func (s *Server) allowedOrigins() []string {
	p := s.apiPortStr()
	out := []string{
		"http://127.0.0.1:" + p,
		"http://localhost:" + p,
		"http://[::1]:" + p,
	}
	// When the user intentionally exposes the UI on a specific network host,
	// trust that host's origin too.
	if h := s.cfg.ListenHost; h != "" && !isLoopbackHost(h) && h != "0.0.0.0" && h != "::" {
		out = append(out, "http://"+net.JoinHostPort(h, p))
	}
	return out
}

func (s *Server) originAllowed(origin string) bool {
	for _, a := range s.allowedOrigins() {
		if origin == a {
			return true
		}
	}
	return false
}

// isLoopbackHost reports whether a host string (no port) is a loopback name/IP.
func isLoopbackHost(host string) bool {
	host = strings.TrimSpace(strings.ToLower(host))
	if host == "localhost" {
		return true
	}
	if ip := net.ParseIP(host); ip != nil {
		return ip.IsLoopback()
	}
	return false
}

func hostnameOf(hostport string) string {
	if h, _, err := net.SplitHostPort(hostport); err == nil {
		return h
	}
	return hostport
}

// strictCORS reflects only an allowed origin (never "*") and answers preflight.
func (s *Server) strictCORS(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		origin := r.Header.Get("Origin")
		if origin != "" && s.originAllowed(origin) {
			w.Header().Set("Access-Control-Allow-Origin", origin)
			w.Header().Set("Vary", "Origin")
			w.Header().Set("Access-Control-Allow-Methods", "GET, POST, PUT, DELETE, OPTIONS")
			w.Header().Set("Access-Control-Allow-Headers", "Content-Type, Authorization, X-Pandora-Token")
		}
		if r.Method == http.MethodOptions {
			w.WriteHeader(http.StatusNoContent)
			return
		}
		next.ServeHTTP(w, r)
	})
}

// hostGuard rejects requests whose Host does not name the local machine. Only
// enforced when bound to loopback (the default); when the user has opted into a
// network bind, the token + origin checks carry the weight.
func (s *Server) hostGuard(next http.Handler) http.Handler {
	loopbackOnly := s.cfg.ListenHost == "" || isLoopbackHost(s.cfg.ListenHost)
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if loopbackOnly && !isLoopbackHost(hostnameOf(r.Host)) {
			http.Error(w, "forbidden host", http.StatusForbidden)
			return
		}
		next.ServeHTTP(w, r)
	})
}

// originGuard rejects a request that carries a cross-origin Origin header. A
// request without an Origin (CLI, curl, native WS without it) passes to the
// token check. Applied to /api and /ws only.
func (s *Server) originGuard(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if origin := r.Header.Get("Origin"); origin != "" && !s.originAllowed(origin) {
			http.Error(w, "forbidden origin", http.StatusForbidden)
			return
		}
		next.ServeHTTP(w, r)
	})
}

// requireToken enforces the per-launch API token. Accepts it from the
// X-Pandora-Token header, an Authorization: Bearer header, or a ?token= query
// param (used by the WebSocket and the CA-download link, which can't set
// headers).
func (s *Server) requireToken(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		want := s.cfg.APIToken
		if want == "" { // token disabled (shouldn't happen) — fail closed
			http.Error(w, "unauthorized", http.StatusUnauthorized)
			return
		}
		got := extractToken(r)
		if subtle.ConstantTimeCompare([]byte(got), []byte(want)) != 1 {
			http.Error(w, "unauthorized", http.StatusUnauthorized)
			return
		}
		next.ServeHTTP(w, r)
	})
}

func extractToken(r *http.Request) string {
	if t := r.Header.Get("X-Pandora-Token"); t != "" {
		return t
	}
	if a := r.Header.Get("Authorization"); strings.HasPrefix(a, "Bearer ") {
		return strings.TrimSpace(a[len("Bearer "):])
	}
	return r.URL.Query().Get("token")
}
