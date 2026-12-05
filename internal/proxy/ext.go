// SPDX-License-Identifier: Apache-2.0
package proxy

import (
	"context"
	"encoding/base64"
	"net/http"
	"net/url"

	"github.com/hamedsj5/pandorabox/internal/ext"
)

// extRequestHookActive / extResponseHookActive report whether any enabled
// extension registers the given hook. The response check feeds transformActive
// so a response-mutating extension forces the buffered path (the body must be
// whole to hand it to the extension).
func (p *Proxy) extRequestHookActive() bool {
	if m := p.getExtManager(); m != nil {
		return m.HasRequestHook()
	}
	return false
}

func (p *Proxy) extResponseHookActive() bool {
	if m := p.getExtManager(); m != nil {
		return m.HasResponseHook()
	}
	return false
}

// runRequestExtensions runs the on_request hooks over the live request. It
// returns the (possibly replaced) body and whether an extension dropped the
// request. Header/method/URL changes are applied in place on req.
func (p *Proxy) runRequestExtensions(req *http.Request, body []byte) ([]byte, bool) {
	m := p.getExtManager()
	if m == nil || !m.HasRequestHook() {
		return body, false
	}
	pkt := ext.Packet{
		Hook:    ext.HookOnRequest,
		Method:  req.Method,
		URL:     req.URL.String(),
		Headers: req.Header.Clone(),
		BodyB64: base64.StdEncoding.EncodeToString(body),
	}
	out, dropped := m.Run(context.Background(), pkt)
	if dropped {
		return body, true
	}
	req.Method = out.Method
	if u, err := url.Parse(out.URL); err == nil && u.Host != "" {
		req.URL = u
		req.Host = u.Host
	}
	req.Header = toHeader(out.Headers)
	if decoded, err := base64.StdEncoding.DecodeString(out.BodyB64); err == nil {
		body = decoded
	}
	return body, false
}

// runResponseExtensions runs the on_response hooks over the buffered response.
// It returns the (possibly replaced) body and whether the response was dropped.
// Status/header changes are applied in place on resp.
func (p *Proxy) runResponseExtensions(resp *http.Response, body []byte) ([]byte, bool) {
	m := p.getExtManager()
	if m == nil || !m.HasResponseHook() {
		return body, false
	}
	reqURL := ""
	if resp.Request != nil && resp.Request.URL != nil {
		reqURL = resp.Request.URL.String()
	}
	pkt := ext.Packet{
		Hook:    ext.HookOnResponse,
		Status:  resp.StatusCode,
		URL:     reqURL,
		Headers: resp.Header.Clone(),
		BodyB64: base64.StdEncoding.EncodeToString(body),
	}
	out, dropped := m.Run(context.Background(), pkt)
	if dropped {
		return body, true
	}
	if out.Status != 0 {
		resp.StatusCode = out.Status
	}
	resp.Header = toHeader(out.Headers)
	if decoded, err := base64.StdEncoding.DecodeString(out.BodyB64); err == nil {
		body = decoded
	}
	return body, false
}

func toHeader(h map[string][]string) http.Header {
	out := http.Header{}
	for k, vs := range h {
		for _, v := range vs {
			out.Add(k, v)
		}
	}
	return out
}
