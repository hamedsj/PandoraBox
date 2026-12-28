// SPDX-License-Identifier: Apache-2.0
package proxy

import (
	"context"
	"fmt"
	"log/slog"
	"net"
	"net/http"
	"net/url"
	"sync"
	"sync/atomic"

	"github.com/hamedsj5/pandorabox/internal/ca"
	"github.com/hamedsj5/pandorabox/internal/config"
	"github.com/hamedsj5/pandorabox/internal/events"
	"github.com/hamedsj5/pandorabox/internal/ext"
	proj "github.com/hamedsj5/pandorabox/internal/project"
	"github.com/hamedsj5/pandorabox/internal/storage"
)

type Proxy struct {
	cfg       *config.Config
	ca        *ca.CA
	certCache *ca.CertCache
	bus       *events.Bus
	intercept *InterceptQueue
	scope     *ScopeChecker

	mu       sync.Mutex
	running  bool
	listener net.Listener

	dbMu sync.RWMutex
	db   *storage.DB

	upstreamMu   sync.RWMutex
	upstreamURL  *url.URL // nil = no upstream proxy
	transportMu  sync.Mutex
	transport    http.RoundTripper
	transportKey string

	mrMu    sync.RWMutex
	mrRules []proj.MatchReplaceRule

	mwMu     sync.RWMutex
	mwRunner *MiddlewareRunner

	extMu  sync.RWMutex
	extMgr *ext.Manager // WASM extension runtime; nil = none loaded

	// clientHello maps a target hostname to the raw TLS ClientHello record the
	// real browser sent for it. The upstream dialer replays this exact
	// fingerprint (JA3/JA4) so the proxy is indistinguishable from whatever
	// browser/version the user actually runs. See captureClientHello / chromeTLSDial.
	clientHello sync.Map // string -> []byte

	requestCount atomic.Int64
	retentionMax atomic.Int64 // cap on loose history rows; 0 = unlimited
}

// storeClientHello records the raw ClientHello record the browser sent for host.
func (p *Proxy) storeClientHello(host string, raw []byte) {
	if len(raw) > 0 {
		p.clientHello.Store(host, raw)
	}
}

// clientHelloFor returns the raw ClientHello captured for host, or nil.
func (p *Proxy) clientHelloFor(host string) []byte {
	if v, ok := p.clientHello.Load(host); ok {
		if b, ok := v.([]byte); ok {
			return b
		}
	}
	return nil
}

func New(cfg *config.Config, db *storage.DB, authority *ca.CA, bus *events.Bus, intercept *InterceptQueue) *Proxy {
	p := &Proxy{
		cfg:       cfg,
		db:        db,
		ca:        authority,
		certCache: ca.NewCertCache(authority),
		bus:       bus,
		intercept: intercept,
		scope:     &ScopeChecker{},
		mwRunner:  NewMiddlewareRunner(),
	}
	p.retentionMax.Store(defaultRetentionMax)
	return p
}

// Retention / disk-reclaim tuning (Phase D).
const (
	// defaultRetentionMax caps loose (non-organized) history rows per project.
	// Organized requests are never evicted. Set to 0 via SetRetentionMax to
	// disable trimming.
	defaultRetentionMax = 50000
	// retentionSweepInterval: run a sweep once every this many captures, so the
	// cap is enforced cheaply rather than on every request.
	retentionSweepInterval = 1000
	// defaultWSFrameCap: keep at most this many frames per WebSocket session.
	defaultWSFrameCap = 5000
)

// SetRetentionMax sets the cap on loose history rows (0 = unlimited).
func (p *Proxy) SetRetentionMax(max int) { p.retentionMax.Store(int64(max)) }

// SetExtensionManager installs (or clears) the WASM extension runtime.
func (p *Proxy) SetExtensionManager(m *ext.Manager) {
	p.extMu.Lock()
	p.extMgr = m
	p.extMu.Unlock()
}

func (p *Proxy) getExtManager() *ext.Manager {
	p.extMu.RLock()
	defer p.extMu.RUnlock()
	return p.extMgr
}

// onCaptured records a capture and, periodically, trims history / WS frames and
// reclaims disk so a long session stays bounded. Called wherever a request is
// persisted, in place of a bare requestCount increment.
func (p *Proxy) onCaptured() {
	n := p.requestCount.Add(1)
	max := p.retentionMax.Load()
	if max <= 0 || n%retentionSweepInterval != 0 {
		return
	}
	db := p.getDB()
	if db == nil {
		return
	}
	if _, err := db.EnforceRetention(int(max)); err != nil {
		slog.Warn("retention sweep", "err", err)
		return
	}
	_ = db.EnforceWSFrameCap(defaultWSFrameCap)
	_ = db.IncrementalVacuum()
}

func (p *Proxy) SetScope(cfg proj.ScopeConfig) {
	p.scope.SetConfig(cfg)
}

func (p *Proxy) SetMatchReplace(rules []proj.MatchReplaceRule) {
	p.mrMu.Lock()
	p.mrRules = rules
	p.mrMu.Unlock()
}

func (p *Proxy) getMatchReplace() []proj.MatchReplaceRule {
	p.mrMu.RLock()
	defer p.mrMu.RUnlock()
	return p.mrRules
}

// MatchReplaceRules returns the active match & replace rules (exported for the
// dry-run/test endpoint).
func (p *Proxy) MatchReplaceRules() []proj.MatchReplaceRule {
	return p.getMatchReplace()
}

func (p *Proxy) getDB() *storage.DB {
	p.dbMu.RLock()
	defer p.dbMu.RUnlock()
	return p.db
}

func (p *Proxy) SetDB(db *storage.DB) {
	p.dbMu.Lock()
	p.db = db
	p.dbMu.Unlock()
}

func (p *Proxy) ApplyConfig(port int, interceptEnabled bool, upstreamURL string) {
	p.intercept.SetEnabled(interceptEnabled)
	// Port changes require a proxy restart; port is noted but not applied live.

	var parsed *url.URL
	if upstreamURL != "" {
		if u, err := url.Parse(upstreamURL); err == nil {
			parsed = u
		} else {
			slog.Warn("Invalid upstream proxy URL, ignoring", "url", upstreamURL, "err", err)
		}
	}
	p.upstreamMu.Lock()
	p.upstreamURL = parsed
	p.upstreamMu.Unlock()

	p.transportMu.Lock()
	if p.transport != nil {
		closeIdleConns(p.transport)
	}
	p.transport = nil
	p.transportKey = ""
	p.transportMu.Unlock()
}

// listenHost returns the interface the proxy binds to (loopback by default).
func (p *Proxy) listenHost() string {
	if p.cfg != nil && p.cfg.ListenHost != "" {
		return p.cfg.ListenHost
	}
	return "127.0.0.1"
}

func (p *Proxy) Start(ctx context.Context) error {
	ln, err := net.Listen("tcp", net.JoinHostPort(p.listenHost(), fmt.Sprintf("%d", p.cfg.ProxyPort)))
	if err != nil {
		return fmt.Errorf("proxy listen: %w", err)
	}

	p.mu.Lock()
	p.listener = ln
	p.running = true
	p.mu.Unlock()

	slog.Info("Proxy listening", "port", p.cfg.ProxyPort)

	go func() {
		<-ctx.Done()
		p.mu.Lock()
		cur := p.listener
		p.mu.Unlock()
		if cur != nil {
			cur.Close()
		}
	}()

	activeLn := ln
	for {
		conn, err := activeLn.Accept()
		if err != nil {
			p.mu.Lock()
			newLn := p.listener
			p.mu.Unlock()
			if newLn != activeLn {
				activeLn = newLn
				continue
			}
			select {
			case <-ctx.Done():
				p.mu.Lock()
				p.running = false
				p.mu.Unlock()
				return nil
			default:
				slog.Error("Accept error", "err", err)
				continue
			}
		}
		go p.handleConn(conn)
	}
}

func (p *Proxy) ChangePort(newPort int) error {
	ln, err := net.Listen("tcp", net.JoinHostPort(p.listenHost(), fmt.Sprintf("%d", newPort)))
	if err != nil {
		return err
	}
	p.mu.Lock()
	old := p.listener
	p.listener = ln
	p.cfg.ProxyPort = newPort
	p.mu.Unlock()
	if old != nil {
		old.Close()
	}
	slog.Info("Proxy port changed", "port", newPort)
	return nil
}

func (p *Proxy) IsRunning() bool {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.running
}

// Port returns the TCP port the proxy listener is currently bound to.
func (p *Proxy) Port() int {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.cfg.ProxyPort
}

func (p *Proxy) RequestCount() int64 {
	return p.requestCount.Load()
}

func (p *Proxy) Stop() {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.listener != nil {
		p.listener.Close()
		p.running = false
	}
	p.transportMu.Lock()
	if p.transport != nil {
		closeIdleConns(p.transport)
	}
	p.transport = nil
	p.transportKey = ""
	p.transportMu.Unlock()
	p.mwRunner.Stop()
}

func (p *Proxy) SetMiddleware(cfg proj.MiddlewareConfig) {
	p.mwMu.Lock()
	p.mwRunner.SetConfig(cfg)
	p.mwMu.Unlock()
}

func (p *Proxy) SetMiddlewareBus(bus *events.Bus) {
	p.mwMu.Lock()
	p.mwRunner.SetBus(bus)
	p.mwMu.Unlock()
}

func (p *Proxy) getMiddlewareRunner() *MiddlewareRunner {
	p.mwMu.RLock()
	defer p.mwMu.RUnlock()
	return p.mwRunner
}

// closeIdleConns calls CloseIdleConnections on rt if it implements the method.
func closeIdleConns(rt http.RoundTripper) {
	type idleCloser interface {
		CloseIdleConnections()
	}
	if c, ok := rt.(idleCloser); ok {
		c.CloseIdleConnections()
	}
}
