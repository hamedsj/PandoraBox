// SPDX-License-Identifier: Apache-2.0
package storage

import (
	"bytes"
	"path/filepath"
	"testing"
)

func openTempDB(t *testing.T) *DB {
	t.Helper()
	db, err := Open(filepath.Join(t.TempDir(), "test.db"))
	if err != nil {
		t.Fatalf("open: %v", err)
	}
	t.Cleanup(func() { db.Close() })
	return db
}

func countBlobs(t *testing.T, db *DB) int {
	t.Helper()
	var n int
	if err := db.QueryRow(`SELECT COUNT(*) FROM blobs`).Scan(&n); err != nil {
		t.Fatalf("count blobs: %v", err)
	}
	return n
}

func TestBlobRoundTripAndDedup(t *testing.T) {
	db := openTempDB(t)

	body := []byte("hello world body")
	raw := []byte("GET / HTTP/1.1\r\nHost: x\r\n\r\nhello world body")

	// Two requests with identical body+raw should store one blob per distinct
	// payload (one body blob, one raw blob) — not four.
	r1 := &Request{Method: "GET", Scheme: "https", Host: "a.test", Path: "/", Headers: "{}", Body: body, Raw: raw}
	r2 := &Request{Method: "GET", Scheme: "https", Host: "b.test", Path: "/", Headers: "{}", Body: body, Raw: raw}
	id1, err := db.SaveRequest(r1)
	if err != nil {
		t.Fatal(err)
	}
	id2, err := db.SaveRequest(r2)
	if err != nil {
		t.Fatal(err)
	}
	if got := countBlobs(t, db); got != 2 {
		t.Fatalf("expected 2 deduped blobs (body+raw), got %d", got)
	}

	// Read back: bodies/raws must match exactly.
	got1, err := db.GetRequest(id1)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(got1.Body, body) || !bytes.Equal(got1.Raw, raw) {
		t.Fatalf("request 1 body/raw mismatch: body=%q raw=%q", got1.Body, got1.Raw)
	}

	// A response whose body equals the request body dedupes against it.
	if _, err := db.SaveResponse(&Response{RequestID: id1, StatusCode: 200, StatusText: "OK", Headers: "{}", Body: body}); err != nil {
		t.Fatal(err)
	}
	if got := countBlobs(t, db); got != 2 {
		t.Fatalf("response with identical body should not add a blob, got %d", got)
	}

	resp, err := db.GetResponseForRequest(id1)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(resp.Body, body) {
		t.Fatalf("response body mismatch: %q", resp.Body)
	}

	// Deleting request 2 keeps shared blobs alive (request 1 still refs them).
	if err := db.DeleteRequest(id2); err != nil {
		t.Fatal(err)
	}
	if got := countBlobs(t, db); got != 2 {
		t.Fatalf("shared blobs must survive while still referenced, got %d", got)
	}

	// Deleting request 1 (and its response) orphans every blob → GC removes all.
	if err := db.DeleteRequest(id1); err != nil {
		t.Fatal(err)
	}
	if got := countBlobs(t, db); got != 0 {
		t.Fatalf("expected all blobs GC'd, got %d", got)
	}
}

func TestBlobBackfillMigration(t *testing.T) {
	db := openTempDB(t)

	// Simulate a pre-v5 row: bytes live in the inline body/raw columns and the
	// hash columns are NULL (as they would be straight after the ALTER, before
	// backfill). Write them directly to bypass SaveRequest's blob path.
	body := []byte("legacy inline body")
	raw := []byte("legacy inline raw")
	res, err := db.Exec(
		`INSERT INTO requests (method, scheme, host, path, query, headers, body, raw, body_hash, raw_hash, tags, user_id)
		 VALUES ('GET','https','legacy.test','/','','{}',?,?,NULL,NULL,'','')`, body, raw)
	if err != nil {
		t.Fatal(err)
	}
	id, _ := res.LastInsertId()
	if _, err := db.Exec(
		`INSERT INTO responses (request_id, status_code, status_text, headers, body, body_hash, duration_ms, size_bytes)
		 VALUES (?,200,'OK','{}',?,NULL,0,0)`, id, []byte("legacy resp body")); err != nil {
		t.Fatal(err)
	}

	// Re-run the migration (idempotent): it must move the inline bytes into blobs.
	if err := migrateBlobsV5(db.DB); err != nil {
		t.Fatalf("backfill: %v", err)
	}

	// Inline columns are now NULL; bytes come from blobs on read.
	var inlineBody, inlineRaw []byte
	if err := db.QueryRow(`SELECT body, raw FROM requests WHERE id = ?`, id).Scan(&inlineBody, &inlineRaw); err != nil {
		t.Fatal(err)
	}
	if inlineBody != nil || inlineRaw != nil {
		t.Fatalf("backfill must null inline columns, got body=%v raw=%v", inlineBody, inlineRaw)
	}

	got, err := db.GetRequest(id)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(got.Body, body) || !bytes.Equal(got.Raw, raw) {
		t.Fatalf("migrated request body/raw mismatch")
	}
	if !bytes.Equal(got.Response.Body, []byte("legacy resp body")) {
		t.Fatalf("migrated response body mismatch")
	}

	// Running it again is a no-op (nothing left to backfill).
	if err := migrateBlobsV5(db.DB); err != nil {
		t.Fatalf("second backfill: %v", err)
	}
}

func TestEmptyBodyStoresNoBlob(t *testing.T) {
	db := openTempDB(t)
	id, err := db.SaveRequest(&Request{Method: "GET", Scheme: "https", Host: "a.test", Path: "/", Headers: "{}"})
	if err != nil {
		t.Fatal(err)
	}
	if got := countBlobs(t, db); got != 0 {
		t.Fatalf("empty body must not create a blob, got %d", got)
	}
	r, err := db.GetRequest(id)
	if err != nil {
		t.Fatal(err)
	}
	if len(r.Body) != 0 {
		t.Fatalf("expected empty body, got %q", r.Body)
	}
}

func TestListRequestsIsNearMetadata(t *testing.T) {
	db := openTempDB(t)
	body := []byte("a request body")
	raw := []byte("POST /x HTTP/1.1\r\n\r\na request body")
	id, err := db.SaveRequest(&Request{Method: "POST", Scheme: "https", Host: "a.test", Path: "/x", Headers: "{}", Body: body, Raw: raw})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := db.SaveResponse(&Response{RequestID: id, StatusCode: 200, StatusText: "OK", Headers: "{}", Body: []byte("resp body")}); err != nil {
		t.Fatal(err)
	}
	list, total, err := db.ListRequests(RequestFilter{Limit: 10})
	if err != nil {
		t.Fatal(err)
	}
	if total != 1 || len(list) != 1 {
		t.Fatalf("expected 1 request, got total=%d len=%d", total, len(list))
	}
	// Request body is kept (joined from blobs); request raw is not.
	if !bytes.Equal(list[0].Body, body) {
		t.Fatalf("list must carry request body, got %q", list[0].Body)
	}
	if len(list[0].Raw) != 0 {
		t.Fatalf("list must not carry request raw, got %q", list[0].Raw)
	}
	if list[0].Response == nil || list[0].Response.StatusCode != 200 {
		t.Fatalf("list must carry response metadata")
	}
	// Response body (the memory hog) must stay out of the list.
	if len(list[0].Response.Body) != 0 {
		t.Fatalf("list must not carry response body, got %q", list[0].Response.Body)
	}
	// Full detail by id still returns every body.
	full, err := db.GetRequest(id)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(full.Body, body) || !bytes.Equal(full.Raw, raw) || !bytes.Equal(full.Response.Body, []byte("resp body")) {
		t.Fatalf("detail fetch must return bodies")
	}
}
