// SPDX-License-Identifier: Apache-2.0

// Example PandoraBox extension (WASI). Build:
//
//	GOOS=wasip1 GOARCH=wasm go build -o tagger.wasm .
//
// It demonstrates the stdio ABI: read one JSON Packet from stdin, write one JSON
// Decision to stdout, diagnostics to stderr. On an on_request hook it tags every
// request with an X-Pandora-Tag header, and drops any request whose URL contains
// "blockme" — showing modify and drop. It needs no permissions (pure compute).
package main

import (
	"encoding/json"
	"fmt"
	"io"
	"os"
	"strings"
)

type packet struct {
	Hook    string              `json:"hook"`
	Method  string              `json:"method"`
	URL     string              `json:"url"`
	Status  int                 `json:"status,omitempty"`
	Headers map[string][]string `json:"headers"`
	BodyB64 string              `json:"body_b64"`
}

type decision struct {
	Action  string              `json:"action"`
	Headers map[string][]string `json:"headers,omitempty"`
}

func main() {
	in, _ := io.ReadAll(os.Stdin)
	var p packet
	if err := json.Unmarshal(in, &p); err != nil {
		fmt.Fprintln(os.Stderr, "tagger: bad packet:", err)
		fmt.Println(`{"action":"pass"}`)
		return
	}
	if p.Hook != "on_request" {
		fmt.Println(`{"action":"pass"}`)
		return
	}
	if strings.Contains(p.URL, "blockme") {
		fmt.Fprintln(os.Stderr, "tagger: blocking", p.URL)
		fmt.Println(`{"action":"drop"}`)
		return
	}
	h := p.Headers
	if h == nil {
		h = map[string][]string{}
	}
	h["X-Pandora-Tag"] = []string{"tagger"}
	out, _ := json.Marshal(decision{Action: "modify", Headers: h})
	os.Stdout.Write(out)
}
