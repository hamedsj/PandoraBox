// SPDX-License-Identifier: Apache-2.0
package proxy

import (
	"encoding/json"
	"io"
	"log/slog"
	"net/http"
	"strings"
	"sync"

	"github.com/hamedsj5/pandorabox/internal/events"
	"github.com/hamedsj5/pandorabox/internal/storage"
)

const (
	// maxBufferBytes: a transform-free response whose declared Content-Length
	// exceeds this is streamed straight through instead of buffered in memory.
	maxBufferBytes = 8 << 20 // 8 MiB
	// maxStoreBytes: cap on how many bytes of a streamed body are persisted. The
	// rest still streams to the client; only the stored copy is truncated. The
	// true byte count is recorded in size_bytes.
	maxStoreBytes = 5 << 20 // 5 MiB
)

// shouldStreamResponse decides whether a transform-free response takes the
// streaming path. Kept deliberately narrow so that every response the buffered
// path handles today stays byte-for-byte identical:
//   - Server-Sent Events (text/event-stream) MUST stream — buffering never
//     returns, so the browser would hang.
//   - A response with a declared Content-Length over maxBufferBytes streams, so
//     a large download uses constant memory instead of a full-size spike.
//
// Chunked responses with an unknown length are left on the buffered path (most
// are small), so their framing to the client is unchanged.
func shouldStreamResponse(resp *http.Response) bool {
	if strings.Contains(strings.ToLower(resp.Header.Get("Content-Type")), "text/event-stream") {
		return true
	}
	return resp.ContentLength > maxBufferBytes
}

// streamResponse persists the request, publishes request.captured, then returns
// the response with its body wrapped so that resp.Write streams it to the client
// while teeing up to maxStoreBytes into storage. The response row is saved (and
// response.received published) when the stream ends — on EOF during Write or on
// the caller's Body.Close(), whichever comes first.
//
// Framing is left as upstream sent it (Content-Length or chunked); unlike the
// buffered path it does not rewrite ContentLength, because a pass-through stream
// changes no bytes and the length is already correct.
func (p *Proxy) streamResponse(resp *http.Response, captured *storage.Request, duration int64) (*http.Response, *storage.Request, error) {
	db := p.getDB()
	if captured.ID == 0 {
		if reqID, err := db.SaveRequest(captured); err != nil {
			slog.Error("Failed to save request", "err", err)
		} else {
			captured.ID = reqID
			p.onCaptured()
		}
	}
	if captured.ID > 0 {
		p.bus.Publish(events.Event{Type: events.EventRequestCaptured, Data: captured})
	}

	// Strip hop-by-hop headers before the response goes to the client (same rule
	// the buffered path applies via removeHopByHop).
	removeHopByHop(resp.Header)
	respHeadersJSON, _ := json.Marshal(resp.Header)
	statusCode := resp.StatusCode
	statusText := http.StatusText(statusCode)

	finalize := func(body []byte, total int64) {
		if captured.ID == 0 {
			return
		}
		respRecord := &storage.Response{
			RequestID:  captured.ID,
			StatusCode: statusCode,
			StatusText: statusText,
			Headers:    string(respHeadersJSON),
			Body:       body,
			DurationMs: duration,
			SizeBytes:  total,
		}
		if respID, err := db.SaveResponse(respRecord); err != nil {
			slog.Error("Failed to save streamed response", "err", err)
		} else {
			respRecord.ID = respID
			captured.Response = respRecord
			p.bus.Publish(events.Event{Type: events.EventResponseReceived, Data: respRecord})
		}
	}

	resp.Body = &streamBody{rc: resp.Body, finalize: finalize}
	return resp, captured, nil
}

// streamBody wraps an upstream response body, capturing up to maxStoreBytes for
// storage while passing every byte through to the reader (resp.Write → client).
// finalize runs exactly once, when the body reaches EOF or is closed.
type streamBody struct {
	rc       io.ReadCloser
	stored   []byte
	total    int64
	once     sync.Once
	finalize func(body []byte, total int64)
}

func (s *streamBody) Read(p []byte) (int, error) {
	n, err := s.rc.Read(p)
	if n > 0 {
		s.total += int64(n)
		if room := maxStoreBytes - len(s.stored); room > 0 {
			take := n
			if take > room {
				take = room
			}
			s.stored = append(s.stored, p[:take]...)
		}
	}
	if err == io.EOF {
		s.done()
	}
	return n, err
}

func (s *streamBody) Close() error {
	s.done()
	return s.rc.Close()
}

func (s *streamBody) done() {
	s.once.Do(func() { s.finalize(s.stored, s.total) })
}
