// SPDX-License-Identifier: Apache-2.0
package proxy

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"net/http/httputil"
	"net/url"
	"strings"
	"time"

	"github.com/hamedsj5/pandorabox/internal/bodydecode"
	"github.com/hamedsj5/pandorabox/internal/events"
	"github.com/hamedsj5/pandorabox/internal/storage"
)

// hopByHopHeaders are connection-scoped headers that must never be forwarded
// between proxy hops, per RFC 7230 §6.1.
var hopByHopHeaders = []string{
	"Connection", "Keep-Alive", "Proxy-Authenticate", "Proxy-Authorization",
	"TE", "Trailers", "Transfer-Encoding", "Upgrade",
	"Proxy-Connection", // non-standard but widely sent
}

// removeHopByHop strips hop-by-hop headers from h.
// It also removes any headers named in the Connection header value itself.
func removeHopByHop(h http.Header) {
	// RFC 7230 §6.1: headers listed in Connection must also be removed.
	for _, v := range h["Connection"] {
		for _, name := range strings.Split(v, ",") {
			h.Del(strings.TrimSpace(name))
		}
	}
	for _, name := range hopByHopHeaders {
		h.Del(name)
	}
}

func (p *Proxy) roundTrip(req *http.Request, scheme string) (*http.Response, *storage.Request, error) {
	if req.Host == "" && req.URL != nil {
		req.Host = req.URL.Host
	}
	// Capture raw request before we strip headers
	rawReq, _ := httputil.DumpRequest(req, true)

	// Snapshot headers and body for storage
	headersJSON, _ := json.Marshal(req.Header)
	var bodyBytes []byte
	if req.Body != nil {
		bodyBytes, _ = io.ReadAll(req.Body)
		req.Body = io.NopCloser(bytes.NewReader(bodyBytes))
	}

	captured := &storage.Request{
		Method:  req.Method,
		Scheme:  scheme,
		Host:    req.Host,
		Path:    req.URL.Path,
		Query:   req.URL.RawQuery,
		Headers: string(headersJSON),
		Body:    bodyBytes,
		Raw:     rawReq,
	}

	// Fast-forward out-of-scope requests without saving or intercepting
	if !p.scope.InScope(req.Host, req.URL.Path) {
		req.RequestURI = ""
		removeHopByHop(req.Header)
		transport := p.makeTransport()
		resp, err := transport.RoundTrip(req)
		if err != nil {
			return nil, nil, fmt.Errorf("upstream: %w", err)
		}
		respBodyBytes, _ := io.ReadAll(resp.Body)
		resp.Body.Close()
		resp.Body = io.NopCloser(bytes.NewReader(respBodyBytes))
		removeHopByHop(resp.Header)
		resp.ContentLength = int64(len(respBodyBytes))
		resp.TransferEncoding = nil
		return resp, nil, nil
	}

	// Handle intercept queue
	if p.intercept.IsEnabled() && p.intercept.Matches(req.Host, req.Method, req.URL.Path, InterceptKindRequest) {
		reqID, err := p.getDB().SaveRequest(captured)
		if err != nil {
			return nil, nil, err
		}
		captured.ID = reqID
		p.onCaptured()

		p.bus.Publish(events.Event{
			Type: events.EventInterceptHeld,
			Data: map[string]interface{}{"request_id": reqID, "kind": "request"},
		})

		decisionCh := p.intercept.HoldRequest(reqID, rawReq)
		decision := <-decisionCh

		if decision.Drop {
			return nil, captured, fmt.Errorf("request dropped")
		}
		if len(decision.ModifiedRaw) > 0 {
			modReq, err := http.ReadRequest(bufio.NewReader(bytes.NewReader(decision.ModifiedRaw)))
			if err == nil {
				modReq.URL.Host = req.URL.Host
				modReq.URL.Scheme = scheme
				req = modReq
			}
		}

		p.bus.Publish(events.Event{
			Type: events.EventInterceptResolved,
			Data: map[string]interface{}{"request_id": reqID, "kind": "request"},
		})
	}

	// Apply match-and-replace rules to request
	rules := p.getMatchReplace()
	if len(rules) > 0 {
		bodyBytes = applyToRequest(rules, req, bodyBytes)
		req.Body = io.NopCloser(bytes.NewReader(bodyBytes))
		req.ContentLength = int64(len(bodyBytes))
	}

	// Apply Python middleware to request
	if mw := p.getMiddlewareRunner(); mw != nil {
		newMethod, newURL, newHeaders, newBody, err := mw.ProcessRequest(
			req.Method, req.URL.String(), req.Header.Clone(), bodyBytes,
		)
		if err != nil {
			slog.Warn("Request middleware error", "err", err)
		} else {
			req.Method = newMethod
			if u, e := url.Parse(newURL); e == nil {
				req.URL = u
				if u.Host != "" {
					req.Host = u.Host
				}
			}
			req.Header = newHeaders
			bodyBytes = newBody
			req.Body = io.NopCloser(bytes.NewReader(bodyBytes))
			req.ContentLength = int64(len(bodyBytes))
		}
	}
	// Apply extension on_request hooks (WASM sandbox). They run after
	// match-replace/middleware so an extension sees the already-transformed
	// request, and can modify it or drop it entirely.
	if newBody, dropped := p.runRequestExtensions(req, bodyBytes); dropped {
		return nil, captured, fmt.Errorf("request dropped by extension")
	} else if newBody != nil {
		bodyBytes = newBody
		req.Body = io.NopCloser(bytes.NewReader(bodyBytes))
		req.ContentLength = int64(len(bodyBytes))
	}
	syncCapturedRequest(captured, req, bodyBytes)

	// Prepare request for upstream:
	// - clear RequestURI so http.Transport uses req.URL
	// - strip all hop-by-hop headers (Connection, Keep-Alive, TE, Upgrade, etc.)
	req.RequestURI = ""
	removeHopByHop(req.Header)

	start := time.Now()
	transport := p.makeTransport()
	resp, err := transport.RoundTrip(req)
	if err != nil {
		// Save the request to DB even on transport failure so it appears in
		// PandoraBox with the failed status rather than silently disappearing.
		if captured.ID == 0 {
			if reqID, saveErr := p.getDB().SaveRequest(captured); saveErr == nil {
				captured.ID = reqID
				p.onCaptured()
				p.bus.Publish(events.Event{Type: events.EventRequestCaptured, Data: captured})
			}
		}
		return nil, captured, fmt.Errorf("upstream: %w", err)
	}

	duration := time.Since(start).Milliseconds()

	mwActive := false
	if mw := p.getMiddlewareRunner(); mw != nil {
		mwActive = mw.Started()
	}

	// Streaming fast-path. When no body transform is configured — no
	// match-replace rules, no Python middleware, no response intercept — a large
	// or open-ended response is streamed straight through to the client instead
	// of being buffered whole in memory. This fixes big downloads (constant
	// memory instead of a multi-hundred-MB spike) and text/event-stream (SSE),
	// which otherwise buffer forever and never reach the browser.
	//
	// Normal-sized responses (Content-Length below maxBufferBytes with a
	// transform-free config, which is most traffic) still take the buffered path
	// below, so their behavior and framing are byte-for-byte unchanged. Any
	// active transform forces the buffered path too, so match-replace/middleware/
	// intercept semantics are never affected.
	responseInterceptActive := p.intercept.IsEnabled() &&
		p.intercept.Matches(req.Host, req.Method, req.URL.Path, InterceptKindResponse)
	transformActive := len(rules) > 0 || mwActive || responseInterceptActive || p.extResponseHookActive()
	if !transformActive && shouldStreamResponse(resp) {
		return p.streamResponse(resp, captured, duration)
	}

	// Read and buffer the response body so we can both store it and replay it.
	respBodyBytes, _ := io.ReadAll(resp.Body)
	resp.Body.Close()

	// Decompress the response body so match-replace res-body rules and Python
	// middleware operate on human-readable content, then re-compress to the
	// wire encoding afterward so the browser still receives what it expects.
	// Only done when a body stage is actually active, to leave pass-through
	// traffic byte-for-byte untouched.
	decoded := false
	origEncoding := resp.Header.Get("Content-Encoding")
	if (mwActive || anyResBodyRule(rules)) && origEncoding != "" && !strings.EqualFold(origEncoding, "identity") {
		if plain, derr := bodydecode.Decode(respBodyBytes, origEncoding); derr == nil {
			respBodyBytes = plain
			decoded = true
		}
	}

	// Apply match-and-replace rules to response
	if len(rules) > 0 {
		respBodyBytes = applyToResponse(rules, resp, respBodyBytes)
	}

	// Apply Python middleware to response
	if mw := p.getMiddlewareRunner(); mw != nil {
		newCode, newText, newHeaders, newBody, err := mw.ProcessResponse(
			resp.StatusCode, resp.Status, resp.Header.Clone(), respBodyBytes,
		)
		if err != nil {
			slog.Warn("Response middleware error", "err", err)
		} else {
			resp.StatusCode = newCode
			resp.Status = newText
			resp.Header = newHeaders
			respBodyBytes = newBody
		}
	}

	// Re-compress to the response's current Content-Encoding (a rule/middleware
	// may have changed or removed it). On failure, strip the header and forward
	// identity so the browser never sees a body that doesn't match its encoding.
	if decoded {
		finalEncoding := resp.Header.Get("Content-Encoding")
		if finalEncoding != "" && !strings.EqualFold(finalEncoding, "identity") {
			if enc, eerr := bodydecode.Encode(respBodyBytes, finalEncoding); eerr == nil {
				respBodyBytes = enc
			} else {
				resp.Header.Del("Content-Encoding")
			}
		}
	}

	// Apply extension on_response hooks (WASM sandbox). The body is fully
	// buffered here (an active response hook forced the buffered path above), so
	// an extension can inspect, rewrite, or drop the response.
	if newBody, dropped := p.runResponseExtensions(resp, respBodyBytes); dropped {
		return nil, captured, fmt.Errorf("response dropped by extension")
	} else {
		respBodyBytes = newBody
	}

	// Optionally intercept the response after upstream returns it.
	if p.intercept.IsEnabled() && p.intercept.Matches(req.Host, req.Method, req.URL.Path, InterceptKindResponse) {
		db := p.getDB()
		if captured.ID == 0 {
			reqID, err := db.SaveRequest(captured)
			if err != nil {
				return nil, nil, err
			}
			captured.ID = reqID
			p.onCaptured()
		}

		resp.Body = io.NopCloser(bytes.NewReader(respBodyBytes))
		rawResp, _ := httputil.DumpResponse(resp, true)

		p.bus.Publish(events.Event{
			Type: events.EventInterceptHeld,
			Data: map[string]interface{}{"request_id": captured.ID, "kind": "response"},
		})

		decisionCh := p.intercept.HoldResponse(captured.ID, rawResp)
		decision := <-decisionCh

		if decision.Drop {
			return nil, captured, fmt.Errorf("response dropped")
		}
		if len(decision.ModifiedRaw) > 0 {
			modResp, err := http.ReadResponse(bufio.NewReader(bytes.NewReader(decision.ModifiedRaw)), req)
			if err == nil {
				resp = modResp
				respBodyBytes, _ = io.ReadAll(resp.Body)
				resp.Body.Close()
			}
		}

		p.bus.Publish(events.Event{
			Type: events.EventInterceptResolved,
			Data: map[string]interface{}{"request_id": captured.ID, "kind": "response"},
		})
	}

	resp.Body = io.NopCloser(bytes.NewReader(respBodyBytes))

	// Strip hop-by-hop headers from the response before forwarding to the browser.
	removeHopByHop(resp.Header)

	// After buffering we know the exact body size. Override ContentLength and
	// clear TransferEncoding so resp.Write() always uses Content-Length framing
	// instead of chunked, avoiding any browser ambiguity.
	resp.ContentLength = int64(len(respBodyBytes))
	resp.TransferEncoding = nil

	respHeadersJSON, _ := json.Marshal(resp.Header)

	// Save to DB (request may already be saved if intercept was enabled)
	db := p.getDB()
	if captured.ID == 0 {
		reqID, err := db.SaveRequest(captured)
		if err != nil {
			slog.Error("Failed to save request", "err", err)
		} else {
			captured.ID = reqID
			p.onCaptured()
		}
	}

	if captured.ID > 0 {
		respRecord := &storage.Response{
			RequestID:  captured.ID,
			StatusCode: resp.StatusCode,
			StatusText: http.StatusText(resp.StatusCode),
			Headers:    string(respHeadersJSON),
			Body:       respBodyBytes,
			DurationMs: duration,
			SizeBytes:  int64(len(respBodyBytes)),
		}
		respID, err := db.SaveResponse(respRecord)
		if err != nil {
			slog.Error("Failed to save response", "err", err)
		} else {
			respRecord.ID = respID
			captured.Response = respRecord
		}

		p.bus.Publish(events.Event{Type: events.EventRequestCaptured, Data: captured})
		p.bus.Publish(events.Event{Type: events.EventResponseReceived, Data: captured.Response})
	}

	return resp, captured, nil
}

// SendRequest sends a fresh HTTP request (used by MCP send_request tool).
func (p *Proxy) SendRequest(method, url string, headers map[string]string, body []byte) (*storage.Request, error) {
	req, err := http.NewRequest(method, url, bytes.NewReader(body))
	if err != nil {
		return nil, err
	}
	if req.URL != nil {
		req.Host = req.URL.Host
	}
	for k, v := range headers {
		req.Header.Set(k, v)
	}
	scheme := req.URL.Scheme
	if scheme == "" {
		scheme = "http"
	}
	resp, captured, err := p.roundTrip(req, scheme)
	// Drain the body so a streamed response is fully read: that is what triggers
	// the stream finalizer to persist the response row (the buffered path has
	// already saved it, so draining a NopCloser here is a harmless no-op).
	if resp != nil && resp.Body != nil {
		_, _ = io.Copy(io.Discard, resp.Body)
		resp.Body.Close()
	}
	return captured, err
}

// replayTimeout bounds a single replay round-trip so a hung upstream can't
// block the caller (and, on the API path, the request goroutine) forever.
const replayTimeout = 60 * time.Second

// ReplayRequest replays a stored request with optional modifications and
// records the result as a self-contained replay — it does NOT write to the
// requests/responses tables, so replay traffic never appears in History, the
// SiteMap, or request counts.
//
// When reqID == 0 and raw is non-empty, the request is built directly from the
// raw bytes without a DB lookup (used by Flows and Intruder). schemeOverride,
// when non-empty ("http"/"https"), forces the transport scheme regardless of
// the original — letting a replay be switched between HTTP and HTTPS.
func (p *Proxy) ReplayRequest(reqID int64, modHeaders map[string]string, modBody []byte, modURL string, raw []byte, schemeOverride string) (*storage.Replay, error) {
	db := p.getDB()

	var req *http.Request
	var snapshot *storage.Request
	var err error

	if reqID == 0 && len(raw) > 0 {
		stub := &storage.Request{Scheme: "http"}
		req, snapshot, err = buildReplayRequestFromRaw(stub, raw)
	} else {
		orig, dbErr := db.GetRequest(reqID)
		if dbErr != nil || orig == nil {
			return nil, fmt.Errorf("request not found: %d", reqID)
		}
		req, snapshot, err = buildReplayRequest(orig, modHeaders, modBody, modURL, raw)
	}
	if err != nil {
		return nil, err
	}
	if req.Host == "" && req.URL != nil {
		req.Host = req.URL.Host
	}

	// Scheme override: lets the user flip a replay between http and https.
	if schemeOverride == "http" || schemeOverride == "https" {
		req.URL.Scheme = schemeOverride
	}

	var originID *int64
	if reqID != 0 {
		originID = &reqID
	}

	var bodyBytes []byte
	if req.Body != nil {
		bodyBytes, _ = io.ReadAll(req.Body)
		req.Body = io.NopCloser(bytes.NewReader(bodyBytes))
	}

	// Match-replace and middleware are applied to replays unconditionally:
	// a replay is a deliberate user action, so the user's rules should run
	// regardless of whether the target is in the passive-capture scope.
	rules := p.getMatchReplace()
	if len(rules) > 0 {
		bodyBytes = applyToRequest(rules, req, bodyBytes)
		req.Body = io.NopCloser(bytes.NewReader(bodyBytes))
		req.ContentLength = int64(len(bodyBytes))
	}
	if mw := p.getMiddlewareRunner(); mw != nil {
		newMethod, newURL, newHeaders, newBody, mwErr := mw.ProcessRequest(
			req.Method, req.URL.String(), req.Header.Clone(), bodyBytes,
		)
		if mwErr != nil {
			slog.Warn("Replay request middleware error", "err", mwErr)
		} else {
			req.Method = newMethod
			if u, e := url.Parse(newURL); e == nil {
				req.URL = u
				if u.Host != "" {
					req.Host = u.Host
				}
			}
			req.Header = newHeaders
			bodyBytes = newBody
			req.Body = io.NopCloser(bytes.NewReader(bodyBytes))
			req.ContentLength = int64(len(bodyBytes))
		}
	}

	syncCapturedRequest(snapshot, req, bodyBytes)
	snapshot.Response = nil

	replay := &storage.Replay{OriginRequestID: originID, Status: "pending", Request: snapshot}
	replayID, err := db.SaveReplay(replay)
	if err != nil {
		return nil, err
	}
	replay.ID = replayID

	ctx, cancel := context.WithTimeout(context.Background(), replayTimeout)
	defer cancel()
	req = req.WithContext(ctx)

	start := time.Now()
	removeHopByHop(req.Header)
	req.RequestURI = ""

	// Authoritative body framing: after match-replace / middleware may have
	// rebuilt req.Body, pin Body, ContentLength, and GetBody to bodyBytes so the
	// outgoing request can never drift (e.g. a stale Content-Length or a body
	// the h2 transport can't rewind, which surfaces as the target rejecting the
	// request with a "missing request body" / 400). Drop any Content-Length
	// header so the field is the single source of truth.
	req.Header.Del("Content-Length")
	req.ContentLength = int64(len(bodyBytes))
	if len(bodyBytes) > 0 {
		req.Body = io.NopCloser(bytes.NewReader(bodyBytes))
		req.GetBody = func() (io.ReadCloser, error) {
			return io.NopCloser(bytes.NewReader(bodyBytes)), nil
		}
	} else {
		req.Body = http.NoBody
		req.GetBody = func() (io.ReadCloser, error) { return http.NoBody, nil }
	}

	transport := p.makeTransport()
	resp, err := transport.RoundTrip(req)
	if err != nil {
		_ = db.UpdateReplayResponse(replayID, nil, "error", err.Error())
		replay.Status = "error"
		replay.Error = err.Error()
		return replay, err
	}
	defer resp.Body.Close()

	duration := time.Since(start).Milliseconds()
	respBodyBytes, _ := io.ReadAll(resp.Body)

	// Decode → process → re-encode, mirroring the live proxy path so replayed
	// responses feed match-replace/middleware human-readable content and store a
	// body consistent with the Content-Encoding header.
	mwActive := false
	if mw := p.getMiddlewareRunner(); mw != nil {
		mwActive = mw.Started()
	}
	decoded := false
	origEncoding := resp.Header.Get("Content-Encoding")
	if (mwActive || anyResBodyRule(rules)) && origEncoding != "" && !strings.EqualFold(origEncoding, "identity") {
		if plain, derr := bodydecode.Decode(respBodyBytes, origEncoding); derr == nil {
			respBodyBytes = plain
			decoded = true
		}
	}

	if len(rules) > 0 {
		respBodyBytes = applyToResponse(rules, resp, respBodyBytes)
	}
	if mw := p.getMiddlewareRunner(); mw != nil {
		newCode, newText, newHeaders, newBody, mwErr := mw.ProcessResponse(
			resp.StatusCode, resp.Status, resp.Header.Clone(), respBodyBytes,
		)
		if mwErr != nil {
			slog.Warn("Replay response middleware error", "err", mwErr)
		} else {
			resp.StatusCode = newCode
			resp.Status = newText
			resp.Header = newHeaders
			respBodyBytes = newBody
		}
	}

	if decoded {
		finalEncoding := resp.Header.Get("Content-Encoding")
		if finalEncoding != "" && !strings.EqualFold(finalEncoding, "identity") {
			if enc, eerr := bodydecode.Encode(respBodyBytes, finalEncoding); eerr == nil {
				respBodyBytes = enc
			} else {
				resp.Header.Del("Content-Encoding")
			}
		}
	}

	respHeadersJSON, _ := json.Marshal(resp.Header)
	respRecord := &storage.Response{
		StatusCode: resp.StatusCode,
		StatusText: http.StatusText(resp.StatusCode),
		Proto:      resp.Proto,
		Headers:    string(respHeadersJSON),
		Body:       respBodyBytes,
		DurationMs: duration,
		SizeBytes:  int64(len(respBodyBytes)),
	}
	if err := db.UpdateReplayResponse(replayID, respRecord, "done", ""); err != nil {
		replay.Status = "error"
		replay.Error = err.Error()
		return replay, err
	}

	replay.Status = "done"
	replay.Response = respRecord
	replay.Request = snapshot

	return replay, nil
}

func syncCapturedRequest(captured *storage.Request, req *http.Request, body []byte) {
	if captured == nil || req == nil {
		return
	}
	headersJSON, _ := json.Marshal(req.Header)
	host := req.Host
	if host == "" && req.URL != nil {
		host = req.URL.Host
	}
	captured.Method = req.Method
	captured.Host = host
	if req.URL != nil {
		captured.Scheme = req.URL.Scheme
		captured.Path = req.URL.Path
		captured.Query = req.URL.RawQuery
	}
	captured.Headers = string(headersJSON)
	captured.Body = body
}

func buildReplayRequest(orig *storage.Request, modHeaders map[string]string, modBody []byte, modURL string, raw []byte) (*http.Request, *storage.Request, error) {
	if len(raw) > 0 {
		return buildReplayRequestFromRaw(orig, raw)
	}

	targetURL := fmt.Sprintf("%s://%s%s", orig.Scheme, orig.Host, orig.Path)
	if orig.Query != "" {
		targetURL += "?" + orig.Query
	}
	if modURL != "" {
		targetURL = modURL
	}

	body := orig.Body
	if modBody != nil {
		body = modBody
	}

	req, err := http.NewRequest(orig.Method, targetURL, bytes.NewReader(body))
	if err != nil {
		return nil, nil, err
	}

	var origHeaders map[string][]string
	json.Unmarshal([]byte(orig.Headers), &origHeaders)
	for k, vs := range origHeaders {
		for _, v := range vs {
			req.Header.Add(k, v)
		}
	}
	for k, v := range modHeaders {
		req.Header.Set(k, v)
	}

	rawReq, _ := httputil.DumpRequest(req, true)
	headersJSON, _ := json.Marshal(req.Header)

	return req, &storage.Request{
		Method:  req.Method,
		Scheme:  req.URL.Scheme,
		Host:    req.URL.Host,
		Path:    req.URL.Path,
		Query:   req.URL.RawQuery,
		Headers: string(headersJSON),
		Body:    body,
		Raw:     rawReq,
	}, nil
}

func buildReplayRequestFromRaw(orig *storage.Request, raw []byte) (*http.Request, *storage.Request, error) {
	req, err := http.ReadRequest(bufio.NewReader(bytes.NewReader(raw)))
	if err != nil {
		return nil, nil, err
	}

	if req.URL.Scheme == "" {
		req.URL.Scheme = orig.Scheme
	}
	if req.URL.Host == "" {
		if req.Host != "" {
			req.URL.Host = req.Host
		} else {
			req.URL.Host = orig.Host
		}
	}
	if req.Host == "" {
		req.Host = req.URL.Host
	}

	body, err := io.ReadAll(req.Body)
	if err != nil {
		return nil, nil, err
	}
	req.Body = io.NopCloser(bytes.NewReader(body))
	req.ContentLength = int64(len(body))

	headersJSON, _ := json.Marshal(req.Header)
	return req, &storage.Request{
		Method:  req.Method,
		Scheme:  req.URL.Scheme,
		Host:    req.URL.Host,
		Path:    req.URL.Path,
		Query:   req.URL.RawQuery,
		Headers: string(headersJSON),
		Body:    body,
		Raw:     raw,
	}, nil
}
