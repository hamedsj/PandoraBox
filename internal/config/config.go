// SPDX-License-Identifier: Apache-2.0
package config

import (
	"github.com/spf13/cobra"
)

type Config struct {
	ProxyPort  int
	APIPort    int
	MCPPort    int
	MCPEnabled bool
	DBPath     string

	// ListenHost is the interface the API and proxy bind to. Defaults to
	// 127.0.0.1 (loopback only). Set to "0.0.0.0" (via --listen) to expose on
	// the network for remote/mobile testing — the API then still requires the
	// auth token.
	ListenHost string
	// APIToken is a random per-launch secret required on every /api and /ws
	// request. Generated at startup.
	APIToken string

	// Team collaboration flags.
	TeamServer       bool   // run as team sync hub (no local proxy)
	TeamPort         int    // WebSocket hub port (default 7778)
	TeamURL          string // outbound client URL, e.g. ws://host:7778
	ServerConfigPath string // path to pandorabox-server.json
}

func FromFlags(cmd *cobra.Command) *Config {
	proxyPort, _ := cmd.Flags().GetInt("proxy-port")
	apiPort, _ := cmd.Flags().GetInt("api-port")
	mcpPort, _ := cmd.Flags().GetInt("mcp-port")
	mcpEnabled, _ := cmd.Flags().GetBool("enable-mcp")
	dbPath, _ := cmd.Flags().GetString("db")
	teamServer, _ := cmd.Flags().GetBool("team-server")
	teamPort, _ := cmd.Flags().GetInt("team-port")
	teamURL, _ := cmd.Flags().GetString("team-url")
	serverConfig, _ := cmd.Flags().GetString("server-config")
	listenHost, _ := cmd.Flags().GetString("listen")
	if listenHost == "" {
		listenHost = "127.0.0.1"
	}
	return &Config{
		ProxyPort:        proxyPort,
		APIPort:          apiPort,
		MCPPort:          mcpPort,
		MCPEnabled:       mcpEnabled,
		DBPath:           dbPath,
		ListenHost:       listenHost,
		TeamServer:       teamServer,
		TeamPort:         teamPort,
		TeamURL:          teamURL,
		ServerConfigPath: serverConfig,
	}
}
