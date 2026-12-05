// SPDX-License-Identifier: Apache-2.0
package proxy

import (
	"bytes"
	"io"
	"net/http"
	"strings"
	"testing"
)

func TestShouldStreamResponse(t *testing.T) {
	sse := &http.Response{Header: http.Header{"Content-Type": {"text/event-stream"}}, ContentLength: -1}
	if !shouldStreamResponse(sse) {
		t.Fatal("SSE must stream")
	}
	big := &http.Response{Header: http.Header{}, ContentLength: maxBufferBytes + 1}
	if !shouldStreamResponse(big) {
		t.Fatal("over-threshold body must stream")
	}
	small := &http.Response{Header: http.Header{"Content-Type": {"application/json"}}, ContentLength: 1024}
	if shouldStreamResponse(small) {
		t.Fatal("small body must not stream")
	}
	chunkedSmall := &http.Response{Header: http.Header{"Content-Type": {"text/html"}}, ContentLength: -1}
	if shouldStreamResponse(chunkedSmall) {
		t.Fatal("chunked unknown-length must stay buffered (not stream)")
	}
}

func TestStreamBodyPassesThroughAndCapsStorage(t *testing.T) {
	// Body larger than the storage cap: the reader must see every byte, but the
	// captured copy is capped, and the finalizer reports the true total.
	payload := bytes.Repeat([]byte("x"), maxStoreBytes+4096)
	var gotBody []byte
	var gotTotal int64
	finalized := 0

	sb := &streamBody{
		rc: io.NopCloser(bytes.NewReader(payload)),
		finalize: func(body []byte, total int64) {
			finalized++
			gotBody = body
			gotTotal = total
		},
	}

	streamed, err := io.ReadAll(sb)
	if err != nil {
		t.Fatalf("read: %v", err)
	}
	if !bytes.Equal(streamed, payload) {
		t.Fatal("every byte must pass through to the client")
	}
	if int64(len(payload)) != gotTotal {
		t.Fatalf("finalizer total = %d, want %d", gotTotal, len(payload))
	}
	if len(gotBody) != maxStoreBytes {
		t.Fatalf("stored copy = %d bytes, want cap %d", len(gotBody), maxStoreBytes)
	}
	// Close must not fire the finalizer a second time.
	sb.Close()
	if finalized != 1 {
		t.Fatalf("finalize ran %d times, want exactly 1", finalized)
	}
}

func TestStreamBodyFinalizesOnCloseWithoutEOF(t *testing.T) {
	// A client that disconnects mid-stream: Close before EOF still persists what
	// was read so far.
	r := io.NopCloser(strings.NewReader("partial payload"))
	done := false
	sb := &streamBody{rc: r, finalize: func(body []byte, total int64) { done = true }}
	buf := make([]byte, 4)
	if _, err := sb.Read(buf); err != nil {
		t.Fatalf("read: %v", err)
	}
	sb.Close()
	if !done {
		t.Fatal("Close must finalize even without EOF")
	}
}
