// SPDX-License-Identifier: Apache-2.0
package storage

// Retention and disk-reclaim helpers (Phase D). These keep a long-running
// project from growing without bound: old history is trimmed, WebSocket frames
// are capped per session, and freed pages are returned to the OS.

// IncrementalVacuum returns freed pages to the filesystem. It is a cheap no-op
// unless the database was created with auto_vacuum=INCREMENTAL (new projects).
func (db *DB) IncrementalVacuum() error {
	_, err := db.Exec(`PRAGMA incremental_vacuum`)
	return err
}

// Compact runs a full VACUUM. Unlike IncrementalVacuum it also switches an
// existing auto_vacuum=NONE database to INCREMENTAL (the pragma was set at Open
// but only applies once the file is rewritten). Expensive on a large DB — call
// it from an explicit "compact" action, not on the hot path.
func (db *DB) Compact() error {
	_, err := db.Exec(`VACUUM`)
	return err
}

// EnforceRetention trims history to at most maxRequests rows, deleting the
// oldest first, and returns how many were removed. maxRequests <= 0 disables
// trimming. Requests saved into an Organizer folder are never evicted — a user
// deliberately kept them — so the cap applies to unsaved history only.
//
// Deletion goes through deleteRequestsTx, so responses, WebSocket data,
// intercept rows and origin-anchored replays are removed too, and orphaned
// blobs are garbage-collected.
func (db *DB) EnforceRetention(maxRequests int) (int, error) {
	if maxRequests <= 0 {
		return 0, nil
	}

	// Ids of the oldest unsaved requests beyond the cap. Organized requests are
	// excluded from the count and from deletion so the cap only trims loose
	// history. Newest rows (highest id) are kept.
	rows, err := db.Query(`
		SELECT id FROM requests
		 WHERE id NOT IN (SELECT request_id FROM organizer_items)
		 ORDER BY id DESC
		 LIMIT -1 OFFSET ?`, maxRequests)
	if err != nil {
		return 0, err
	}
	var ids []int64
	for rows.Next() {
		var id int64
		if err := rows.Scan(&id); err != nil {
			rows.Close()
			return 0, err
		}
		ids = append(ids, id)
	}
	rows.Close()
	if err := rows.Err(); err != nil {
		return 0, err
	}
	if len(ids) == 0 {
		return 0, nil
	}
	if err := db.DeleteRequests(ids); err != nil {
		return 0, err
	}
	return len(ids), nil
}

// EnforceWSFrameCap keeps at most maxPerSession frames for each WebSocket
// session, deleting the oldest frames of any session that exceeds the cap.
// maxPerSession <= 0 disables the cap.
func (db *DB) EnforceWSFrameCap(maxPerSession int) error {
	if maxPerSession <= 0 {
		return nil
	}
	// For each session, delete frames older than the newest maxPerSession
	// (lowest ids first within the session).
	_, err := db.Exec(`
		DELETE FROM websocket_frames
		 WHERE id IN (
		   SELECT f.id FROM websocket_frames f
		   WHERE (
		     SELECT COUNT(*) FROM websocket_frames g
		      WHERE g.session_id = f.session_id AND g.id > f.id
		   ) >= ?
		 )`, maxPerSession)
	return err
}
