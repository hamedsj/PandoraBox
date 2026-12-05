// SPDX-License-Identifier: Apache-2.0
package storage

import (
	"crypto/sha256"
	"database/sql"
	"encoding/hex"
)

// execer is satisfied by *sql.DB, *sql.Tx and *DB. It lets the blob helpers run
// either standalone or inside a migration/delete transaction.
type execer interface {
	Exec(query string, args ...interface{}) (sql.Result, error)
}

// putBlob stores body bytes content-addressed by their sha256 and returns the
// hex hash. Identical bytes are stored once (INSERT OR IGNORE), so a resource
// fetched many times — or a request replayed repeatedly — costs one row.
//
// Empty/nil bytes return "" and store nothing: a NULL/empty body_hash means
// "no body", which keeps readers simple (no sentinel hash for the empty blob).
func putBlob(e execer, data []byte) (string, error) {
	if len(data) == 0 {
		return "", nil
	}
	sum := sha256.Sum256(data)
	h := hex.EncodeToString(sum[:])
	if _, err := e.Exec(
		`INSERT OR IGNORE INTO blobs (hash, data, size) VALUES (?, ?, ?)`,
		h, data, len(data),
	); err != nil {
		return "", err
	}
	return h, nil
}

// getBlob returns the bytes for a content hash, or nil if the hash is empty or
// absent.
func (db *DB) getBlob(hash string) ([]byte, error) {
	if hash == "" {
		return nil, nil
	}
	var data []byte
	err := db.QueryRow(`SELECT data FROM blobs WHERE hash = ?`, hash).Scan(&data)
	if err == sql.ErrNoRows {
		return nil, nil
	}
	return data, err
}

// resolveBody returns the stored body for a row: the content-addressed blob when
// hash is set, otherwise the legacy inline bytes (for rows captured before the
// v5 migration, or when a blob lookup somehow misses).
func (db *DB) resolveBody(hash string, inline []byte) ([]byte, error) {
	if hash == "" {
		return inline, nil
	}
	data, err := db.getBlob(hash)
	if err != nil {
		return nil, err
	}
	if data == nil {
		return inline, nil
	}
	return data, nil
}

// gcBlobs deletes blobs no longer referenced by any request or response. Run it
// inside the same transaction as a delete/clear so a crash can't orphan rows.
func gcBlobs(e execer) error {
	_, err := e.Exec(`
		DELETE FROM blobs
		 WHERE hash NOT IN (SELECT body_hash FROM requests  WHERE body_hash IS NOT NULL)
		   AND hash NOT IN (SELECT raw_hash  FROM requests  WHERE raw_hash  IS NOT NULL)
		   AND hash NOT IN (SELECT body_hash FROM responses WHERE body_hash IS NOT NULL)`)
	return err
}
