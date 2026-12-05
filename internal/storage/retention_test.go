// SPDX-License-Identifier: Apache-2.0
package storage

import "testing"

func TestEnforceRetentionKeepsNewestAndOrganized(t *testing.T) {
	db := openTempDB(t)

	ids := make([]int64, 0, 10)
	for i := 0; i < 10; i++ {
		id, err := db.SaveRequest(&Request{Method: "GET", Scheme: "https", Host: "a.test", Path: "/", Headers: "{}"})
		if err != nil {
			t.Fatal(err)
		}
		ids = append(ids, id)
	}

	// Save the OLDEST request into an organizer folder; it must survive the cap.
	folderID, err := db.CreateOrganizerFolder(&OrganizerFolder{Name: "keep"})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := db.AddOrganizerItem(&OrganizerItem{FolderID: folderID, RequestID: ids[0]}); err != nil {
		t.Fatal(err)
	}

	// Cap to 3 loose rows → delete the 6 oldest UNORGANIZED (ids[1..6]); keep the
	// 3 newest (ids[7,8,9]) plus the organized ids[0] = 4 rows total.
	deleted, err := db.EnforceRetention(3)
	if err != nil {
		t.Fatal(err)
	}
	if deleted != 6 {
		t.Fatalf("expected 6 deleted, got %d", deleted)
	}
	n, err := db.CountRequests()
	if err != nil {
		t.Fatal(err)
	}
	if n != 4 {
		t.Fatalf("expected 4 rows remaining (3 newest + 1 organized), got %d", n)
	}
	// The organized oldest request is still present.
	if r, err := db.GetRequest(ids[0]); err != nil || r == nil {
		t.Fatalf("organized request must survive retention (err=%v)", err)
	}
	// A disabled cap is a no-op.
	if d, err := db.EnforceRetention(0); err != nil || d != 0 {
		t.Fatalf("maxRequests<=0 must be a no-op, got d=%d err=%v", d, err)
	}
}

func TestEnforceWSFrameCap(t *testing.T) {
	db := openTempDB(t)
	reqID, err := db.SaveRequest(&Request{Method: "GET", Scheme: "wss", Host: "a.test", Path: "/", Headers: "{}"})
	if err != nil {
		t.Fatal(err)
	}
	sess, err := db.SaveWebSocketSession(reqID)
	if err != nil {
		t.Fatal(err)
	}
	for i := 0; i < 20; i++ {
		if err := db.SaveWebSocketFrame(&WebSocketFrame{SessionID: sess, Direction: "c2s", Opcode: 1, Fin: 1, Length: 1}); err != nil {
			t.Fatal(err)
		}
	}
	if err := db.EnforceWSFrameCap(5); err != nil {
		t.Fatal(err)
	}
	var n int
	if err := db.QueryRow(`SELECT COUNT(*) FROM websocket_frames WHERE session_id = ?`, sess).Scan(&n); err != nil {
		t.Fatal(err)
	}
	if n != 5 {
		t.Fatalf("expected 5 frames kept, got %d", n)
	}
}

func TestListRequestsKeyset(t *testing.T) {
	db := openTempDB(t)
	var ids []int64
	for i := 0; i < 10; i++ {
		id, err := db.SaveRequest(&Request{Method: "GET", Scheme: "https", Host: "a.test", Path: "/", Headers: "{}"})
		if err != nil {
			t.Fatal(err)
		}
		ids = append(ids, id)
	}
	// Keyset page 1: before the highest id + 1 → newest 4 in id-DESC order
	// (10,9,8,7). Uses the keyset path (ORDER BY id DESC), unaffected by equal
	// timestamps in a fast test loop.
	p1, _, err := db.ListRequests(RequestFilter{Limit: 4, BeforeID: ids[9] + 1})
	if err != nil {
		t.Fatal(err)
	}
	if len(p1) != 4 || p1[0].ID != ids[9] {
		t.Fatalf("page1 wrong: len=%d first=%d", len(p1), p1[0].ID)
	}
	// Keyset page after the last id of page1 → next 4 (6,5,4,3).
	before := p1[len(p1)-1].ID
	p2, _, err := db.ListRequests(RequestFilter{Limit: 4, BeforeID: before})
	if err != nil {
		t.Fatal(err)
	}
	if len(p2) != 4 || p2[0].ID != before-1 {
		t.Fatalf("page2 wrong: len=%d first=%d (before=%d)", len(p2), p2[0].ID, before)
	}
	// No overlap with page1.
	for _, r := range p2 {
		if r.ID >= before {
			t.Fatalf("keyset overlap: %d >= %d", r.ID, before)
		}
	}
}
