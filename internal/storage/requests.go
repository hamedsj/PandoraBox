// SPDX-License-Identifier: Apache-2.0
package storage

import (
	"database/sql"
	"fmt"
	"strings"
)

type RequestFilter struct {
	Host        string
	Method      string
	StatusMin   int
	StatusMax   int
	Search      string
	UserID      string // filter by team member; empty = all users
	ContentType string // substring match against response Content-Type header
	Limit       int
	Offset      int
	// BeforeID enables keyset pagination: when > 0 the page returns rows with
	// id < BeforeID, ordered by id DESC (newest first), and Offset is ignored.
	// This stays fast on large projects where a deep OFFSET would scan every
	// skipped row.
	BeforeID int64
}

// buildRequestsWhere constructs the WHERE clause and args shared by ListRequests
// and ListRequestsWithBodies.
func buildRequestsWhere(f RequestFilter) (string, []interface{}) {
	var where []string
	var args []interface{}

	if f.Host != "" {
		where = append(where, "r.host LIKE ?")
		args = append(args, "%"+f.Host+"%")
	}
	if f.Method != "" {
		where = append(where, "r.method = ?")
		args = append(args, strings.ToUpper(f.Method))
	}
	if f.Search != "" {
		where = append(where, "(r.host LIKE ? OR r.path LIKE ? OR r.query LIKE ?)")
		args = append(args, "%"+f.Search+"%", "%"+f.Search+"%", "%"+f.Search+"%")
	}
	if f.StatusMin > 0 {
		where = append(where, "resp.status_code >= ?")
		args = append(args, f.StatusMin)
	}
	if f.StatusMax > 0 {
		where = append(where, "resp.status_code <= ?")
		args = append(args, f.StatusMax)
	}
	if f.UserID != "" {
		where = append(where, "r.user_id = ?")
		args = append(args, f.UserID)
	}
	if f.ContentType != "" {
		where = append(where, "LOWER(COALESCE(resp.headers,'')) LIKE ?")
		args = append(args, "%"+strings.ToLower(f.ContentType)+"%")
	}

	if len(where) == 0 {
		return "", args
	}
	return "WHERE " + strings.Join(where, " AND "), args
}

func (db *DB) SaveRequest(r *Request) (int64, error) {
	// Store the body and raw wire bytes content-addressed in `blobs`; the row
	// keeps only their hashes. The inline body/raw columns stay NULL on new rows.
	bodyHash, err := putBlob(db, r.Body)
	if err != nil {
		return 0, err
	}
	rawHash, err := putBlob(db, r.Raw)
	if err != nil {
		return 0, err
	}
	res, err := db.Exec(
		`INSERT INTO requests (method, scheme, host, path, query, headers, body_hash, raw_hash, tags, user_id)
		 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
		r.Method, r.Scheme, r.Host, r.Path, r.Query,
		r.Headers, nullIfEmpty(bodyHash), nullIfEmpty(rawHash), r.Tags, r.UserID,
	)
	if err != nil {
		return 0, err
	}
	return res.LastInsertId()
}

func (db *DB) SaveResponse(resp *Response) (int64, error) {
	bodyHash, err := putBlob(db, resp.Body)
	if err != nil {
		return 0, err
	}
	res, err := db.Exec(
		`INSERT INTO responses (request_id, status_code, status_text, headers, body_hash, raw, duration_ms, size_bytes)
		 VALUES (?, ?, ?, ?, ?, ?, ?, ?)`,
		resp.RequestID, resp.StatusCode, resp.StatusText, resp.Headers,
		nullIfEmpty(bodyHash), resp.Raw, resp.DurationMs, resp.SizeBytes,
	)
	if err != nil {
		return 0, err
	}
	return res.LastInsertId()
}

func (db *DB) GetRequest(id int64) (*Request, error) {
	r := &Request{}
	var bodyHash, rawHash sql.NullString
	var inlineBody, inlineRaw []byte
	err := db.QueryRow(
		`SELECT id, method, scheme, host, path, query, headers, body, raw, body_hash, raw_hash, timestamp, tags, user_id
		 FROM requests WHERE id = ?`, id,
	).Scan(&r.ID, &r.Method, &r.Scheme, &r.Host, &r.Path,
		&r.Query, &r.Headers, &inlineBody, &inlineRaw, &bodyHash, &rawHash, &r.Timestamp, &r.Tags, &r.UserID)
	if err == sql.ErrNoRows {
		return nil, nil
	}
	if err != nil {
		return nil, err
	}
	if r.Body, err = db.resolveBody(bodyHash.String, inlineBody); err != nil {
		return nil, err
	}
	if r.Raw, err = db.resolveBody(rawHash.String, inlineRaw); err != nil {
		return nil, err
	}

	resp, err := db.GetResponseForRequest(id)
	if err != nil {
		return nil, err
	}
	r.Response = resp
	return r, nil
}

func (db *DB) GetResponseForRequest(requestID int64) (*Response, error) {
	resp := &Response{}
	var bodyHash sql.NullString
	var inlineBody []byte
	err := db.QueryRow(
		`SELECT id, request_id, status_code, status_text, headers, body, body_hash, raw, duration_ms, size_bytes, timestamp
		 FROM responses WHERE request_id = ? ORDER BY id DESC LIMIT 1`, requestID,
	).Scan(&resp.ID, &resp.RequestID, &resp.StatusCode, &resp.StatusText,
		&resp.Headers, &inlineBody, &bodyHash, &resp.Raw, &resp.DurationMs, &resp.SizeBytes, &resp.Timestamp)
	if err == sql.ErrNoRows {
		return nil, nil
	}
	if err != nil {
		return nil, err
	}
	if resp.Body, err = db.resolveBody(bodyHash.String, inlineBody); err != nil {
		return nil, err
	}
	return resp, nil
}

func (db *DB) ListRequests(f RequestFilter) ([]*Request, int, error) {
	if f.Limit <= 0 {
		f.Limit = 50
	}

	whereClause, args := buildRequestsWhere(f)

	countQuery := fmt.Sprintf(`
		SELECT COUNT(*) FROM requests r
		LEFT JOIN responses resp ON resp.request_id = r.id
		%s`, whereClause)

	var total int
	if err := db.QueryRow(countQuery, args...).Scan(&total); err != nil {
		return nil, 0, err
	}

	// Near-metadata list: the request body is joined inline (it is small and the
	// Repeater/Intruder/copy actions need it), but the response body/raw — the
	// real memory hog (JS bundles, images, API payloads) — is deliberately left
	// out. The inspector re-fetches full response detail (bodies via blobs) by
	// id when a row is opened, so the list stays proportional to request count,
	// not response volume. COALESCE falls back to the legacy inline column for
	// any row not yet moved into `blobs` by the v5 migration.
	// Keyset pagination (WHERE id < ? ORDER BY id DESC) when BeforeID is set,
	// else the classic timestamp-ordered OFFSET page (unchanged behavior).
	var query string
	if f.BeforeID > 0 {
		pageWhere := whereClause
		if pageWhere == "" {
			pageWhere = "WHERE r.id < ?"
		} else {
			pageWhere += " AND r.id < ?"
		}
		query = fmt.Sprintf(`
			SELECT r.id, r.method, r.scheme, r.host, r.path, r.query,
			       r.headers, COALESCE(rb.data, r.body), r.timestamp, r.tags, r.user_id,
			       resp.id, resp.status_code, resp.status_text, resp.duration_ms, resp.size_bytes
			FROM requests r
			LEFT JOIN responses resp ON resp.request_id = r.id
			LEFT JOIN blobs rb ON rb.hash = r.body_hash
			%s
			ORDER BY r.id DESC
			LIMIT ?`, pageWhere)
		args = append(args, f.BeforeID, f.Limit)
	} else {
		query = fmt.Sprintf(`
			SELECT r.id, r.method, r.scheme, r.host, r.path, r.query,
			       r.headers, COALESCE(rb.data, r.body), r.timestamp, r.tags, r.user_id,
			       resp.id, resp.status_code, resp.status_text, resp.duration_ms, resp.size_bytes
			FROM requests r
			LEFT JOIN responses resp ON resp.request_id = r.id
			LEFT JOIN blobs rb ON rb.hash = r.body_hash
			%s
			ORDER BY r.timestamp DESC
			LIMIT ? OFFSET ?`, whereClause)
		args = append(args, f.Limit, f.Offset)
	}
	rows, err := db.Query(query, args...)
	if err != nil {
		return nil, 0, err
	}
	defer rows.Close()

	var requests []*Request
	for rows.Next() {
		r := &Request{}
		var respID sql.NullInt64
		var statusCode sql.NullInt64
		var statusText sql.NullString
		var durationMs sql.NullInt64
		var sizeBytes sql.NullInt64
		var ts string

		err := rows.Scan(
			&r.ID, &r.Method, &r.Scheme, &r.Host, &r.Path, &r.Query,
			&r.Headers, &r.Body, &ts, &r.Tags, &r.UserID,
			&respID, &statusCode, &statusText, &durationMs, &sizeBytes,
		)
		if err != nil {
			return nil, 0, err
		}
		r.Timestamp = parseDBTime(ts)
		if respID.Valid {
			r.Response = &Response{
				ID:         respID.Int64,
				RequestID:  r.ID,
				StatusCode: int(statusCode.Int64),
				StatusText: statusText.String,
				DurationMs: durationMs.Int64,
				SizeBytes:  sizeBytes.Int64,
			}
		}
		requests = append(requests, r)
	}
	return requests, total, rows.Err()
}

// ListRequestsForExport returns full request + response data (including bodies)
// for use by the export endpoint. Unlike ListRequestsWithBodies, requests
// without responses are included. If ids is non-empty, only those IDs are
// returned (filter is ignored).
func (db *DB) ListRequestsForExport(ids []int64, f RequestFilter) ([]*Request, error) {
	if len(ids) > 0 {
		result := make([]*Request, 0, len(ids))
		for _, id := range ids {
			r, err := db.GetRequest(id)
			if err != nil {
				return nil, err
			}
			if r != nil {
				result = append(result, r)
			}
		}
		return result, nil
	}

	if f.Limit <= 0 {
		f.Limit = 1000
	}
	if f.Limit > 5000 {
		f.Limit = 5000
	}

	whereClause, args := buildRequestsWhere(f)

	query := fmt.Sprintf(`
		SELECT r.id, r.method, r.scheme, r.host, r.path, r.query,
		       r.headers, r.body, r.body_hash, r.timestamp, r.tags, r.user_id,
		       resp.id, resp.status_code, resp.status_text,
		       resp.headers, resp.body, resp.body_hash, resp.duration_ms, resp.size_bytes
		FROM requests r
		LEFT JOIN responses resp ON resp.request_id = r.id
		%s
		ORDER BY r.timestamp DESC
		LIMIT ?`, whereClause)

	args = append(args, f.Limit)
	rows, err := db.Query(query, args...)
	if err != nil {
		return nil, err
	}

	// Body hashes to resolve after the cursor is closed (a single DB connection
	// cannot run a blob lookup while this rows iterator is open).
	type pending struct {
		reqHash  sql.NullString
		respHash sql.NullString
		resp     *Response
	}
	var requests []*Request
	var pend []pending
	for rows.Next() {
		r := &Request{}
		var reqBodyHash sql.NullString
		var respID sql.NullInt64
		var statusCode sql.NullInt64
		var statusText sql.NullString
		var respHeaders sql.NullString
		var respBody []byte
		var respBodyHash sql.NullString
		var durationMs sql.NullInt64
		var sizeBytes sql.NullInt64
		var ts string

		if err := rows.Scan(
			&r.ID, &r.Method, &r.Scheme, &r.Host, &r.Path, &r.Query,
			&r.Headers, &r.Body, &reqBodyHash, &ts, &r.Tags, &r.UserID,
			&respID, &statusCode, &statusText,
			&respHeaders, &respBody, &respBodyHash, &durationMs, &sizeBytes,
		); err != nil {
			rows.Close()
			return nil, err
		}
		r.Timestamp = parseDBTime(ts)
		p := pending{reqHash: reqBodyHash}
		if respID.Valid {
			r.Response = &Response{
				ID:         respID.Int64,
				RequestID:  r.ID,
				StatusCode: int(statusCode.Int64),
				StatusText: statusText.String,
				Headers:    respHeaders.String,
				Body:       respBody,
				DurationMs: durationMs.Int64,
				SizeBytes:  sizeBytes.Int64,
			}
			p.respHash = respBodyHash
			p.resp = r.Response
		}
		requests = append(requests, r)
		pend = append(pend, p)
	}
	rows.Close()
	if err := rows.Err(); err != nil {
		return nil, err
	}
	for i, r := range requests {
		if r.Body, err = db.resolveBody(pend[i].reqHash.String, r.Body); err != nil {
			return nil, err
		}
		if pend[i].resp != nil {
			if pend[i].resp.Body, err = db.resolveBody(pend[i].respHash.String, pend[i].resp.Body); err != nil {
				return nil, err
			}
		}
	}
	return requests, nil
}

// ListRequestsWithBodies is like ListRequests but also fetches the full response
// headers and body. Only requests that have a response are returned.
// This is intended for analysis tools (grep_responses, export_responses).
func (db *DB) ListRequestsWithBodies(f RequestFilter) ([]*Request, int, error) {
	if f.Limit <= 0 {
		f.Limit = 50000
	}

	whereClause, args := buildRequestsWhere(f)

	// Always restrict to requests that have a response.
	if whereClause == "" {
		whereClause = "WHERE resp.id IS NOT NULL"
	} else {
		whereClause += " AND resp.id IS NOT NULL"
	}

	countQuery := fmt.Sprintf(`
		SELECT COUNT(*) FROM requests r
		LEFT JOIN responses resp ON resp.request_id = r.id
		%s`, whereClause)

	var total int
	if err := db.QueryRow(countQuery, args...).Scan(&total); err != nil {
		return nil, 0, err
	}

	query := fmt.Sprintf(`
		SELECT r.id, r.method, r.scheme, r.host, r.path, r.query,
		       r.headers, r.body, r.body_hash, r.timestamp, r.tags, r.user_id,
		       resp.id, resp.status_code, resp.status_text,
		       resp.headers, resp.body, resp.body_hash, resp.duration_ms, resp.size_bytes
		FROM requests r
		LEFT JOIN responses resp ON resp.request_id = r.id
		%s
		ORDER BY r.timestamp DESC
		LIMIT ? OFFSET ?`, whereClause)

	args = append(args, f.Limit, f.Offset)
	rows, err := db.Query(query, args...)
	if err != nil {
		return nil, 0, err
	}

	type pending struct {
		reqHash  sql.NullString
		respHash sql.NullString
		resp     *Response
	}
	var requests []*Request
	var pend []pending
	for rows.Next() {
		r := &Request{}
		resp := &Response{}
		var ts string
		var reqBodyHash sql.NullString
		var respHeaders sql.NullString
		var respBody []byte
		var respBodyHash sql.NullString

		if err := rows.Scan(
			&r.ID, &r.Method, &r.Scheme, &r.Host, &r.Path, &r.Query,
			&r.Headers, &r.Body, &reqBodyHash, &ts, &r.Tags, &r.UserID,
			&resp.ID, &resp.StatusCode, &resp.StatusText,
			&respHeaders, &respBody, &respBodyHash, &resp.DurationMs, &resp.SizeBytes,
		); err != nil {
			rows.Close()
			return nil, 0, err
		}
		r.Timestamp = parseDBTime(ts)
		resp.RequestID = r.ID
		resp.Headers = respHeaders.String
		resp.Body = respBody
		r.Response = resp
		requests = append(requests, r)
		pend = append(pend, pending{reqHash: reqBodyHash, respHash: respBodyHash, resp: resp})
	}
	rows.Close()
	if err := rows.Err(); err != nil {
		return nil, 0, err
	}
	for i, r := range requests {
		if r.Body, err = db.resolveBody(pend[i].reqHash.String, r.Body); err != nil {
			return nil, 0, err
		}
		if pend[i].resp.Body, err = db.resolveBody(pend[i].respHash.String, pend[i].resp.Body); err != nil {
			return nil, 0, err
		}
	}
	return requests, total, nil
}

func (db *DB) DeleteRequest(id int64) error {
	return db.DeleteRequests([]int64{id})
}

func (db *DB) RequestIDsByHost(host string) ([]int64, error) {
	rows, err := db.Query(`SELECT id FROM requests WHERE host = ?`, host)
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	var ids []int64
	for rows.Next() {
		var id int64
		if err := rows.Scan(&id); err != nil {
			return nil, err
		}
		ids = append(ids, id)
	}
	return ids, rows.Err()
}

func (db *DB) DeleteRequestsByHost(host string) ([]int64, error) {
	ids, err := db.RequestIDsByHost(host)
	if err != nil {
		return nil, err
	}
	if err := db.DeleteRequests(ids); err != nil {
		return nil, err
	}
	return ids, nil
}

func (db *DB) UpdateRequestTags(id int64, tags string) error {
	_, err := db.Exec(`UPDATE requests SET tags = ? WHERE id = ?`, tags, id)
	return err
}

func (db *DB) DeleteRequests(ids []int64) error {
	if len(ids) == 0 {
		return nil
	}

	tx, err := db.Begin()
	if err != nil {
		return err
	}
	defer tx.Rollback()

	if err := deleteRequestsTx(tx, ids); err != nil {
		return err
	}

	return tx.Commit()
}

func (db *DB) ClearRequests() error {
	tx, err := db.Begin()
	if err != nil {
		return err
	}
	defer tx.Rollback()

	if _, err := tx.Exec(`DELETE FROM websocket_frames`); err != nil {
		return err
	}
	if _, err := tx.Exec(`DELETE FROM websocket_sessions`); err != nil {
		return err
	}
	if _, err := tx.Exec(`DELETE FROM intercept_queue`); err != nil {
		return err
	}
	if _, err := tx.Exec(`DELETE FROM replays`); err != nil {
		return err
	}
	if _, err := tx.Exec(`DELETE FROM responses`); err != nil {
		return err
	}
	if _, err := tx.Exec(`DELETE FROM requests`); err != nil {
		return err
	}
	// Every body/raw blob is now orphaned.
	if _, err := tx.Exec(`DELETE FROM blobs`); err != nil {
		return err
	}

	return tx.Commit()
}

// ClearRequestsByUser deletes all requests (and their related rows) captured by a specific
// team member. Pass an empty string to clear all requests (same behaviour as ClearRequests).
func (db *DB) ClearRequestsByUser(userID string) error {
	if userID == "" {
		return db.ClearRequests()
	}

	// Collect IDs for this user, then delegate to the existing batch-delete helper.
	rows, err := db.Query(`SELECT id FROM requests WHERE user_id = ?`, userID)
	if err != nil {
		return err
	}
	var ids []int64
	for rows.Next() {
		var id int64
		if err := rows.Scan(&id); err != nil {
			rows.Close()
			return err
		}
		ids = append(ids, id)
	}
	rows.Close()
	if err := rows.Err(); err != nil {
		return err
	}
	return db.DeleteRequests(ids)
}

func (db *DB) CountRequests() (int64, error) {
	var n int64
	err := db.QueryRow(`SELECT COUNT(*) FROM requests`).Scan(&n)
	return n, err
}

// CountRequestsByUser returns the number of requests captured by a specific user.
func (db *DB) CountRequestsByUser(userID string) (int64, error) {
	var n int64
	err := db.QueryRow(`SELECT COUNT(*) FROM requests WHERE user_id = ?`, userID).Scan(&n)
	return n, err
}

func deleteRequestsTx(tx *sql.Tx, ids []int64) error {
	placeholders := make([]string, 0, len(ids))
	args := make([]interface{}, 0, len(ids))
	for _, id := range ids {
		placeholders = append(placeholders, "?")
		args = append(args, id)
	}
	inClause := strings.Join(placeholders, ", ")

	if _, err := tx.Exec(
		fmt.Sprintf(`DELETE FROM websocket_frames WHERE session_id IN (SELECT id FROM websocket_sessions WHERE request_id IN (%s))`, inClause),
		args...,
	); err != nil {
		return err
	}
	if _, err := tx.Exec(
		fmt.Sprintf(`DELETE FROM websocket_sessions WHERE request_id IN (%s)`, inClause),
		args...,
	); err != nil {
		return err
	}
	if _, err := tx.Exec(
		fmt.Sprintf(`DELETE FROM intercept_queue WHERE request_id IN (%s)`, inClause),
		args...,
	); err != nil {
		return err
	}

	// Replays are self-contained (no request_id/response_id FK). Deleting a
	// history request removes the replays that were anchored on it as origin.
	if _, err := tx.Exec(
		fmt.Sprintf(`DELETE FROM replays WHERE origin_request_id IN (%s)`, inClause),
		args...,
	); err != nil {
		return err
	}
	if _, err := tx.Exec(
		fmt.Sprintf(`DELETE FROM responses WHERE request_id IN (%s)`, inClause),
		args...,
	); err != nil {
		return err
	}
	if _, err := tx.Exec(
		fmt.Sprintf(`DELETE FROM requests WHERE id IN (%s)`, inClause),
		args...,
	); err != nil {
		return err
	}

	// Reclaim any body/raw blobs no longer referenced by the surviving rows.
	if err := gcBlobs(tx); err != nil {
		return err
	}

	return nil
}
