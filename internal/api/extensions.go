// SPDX-License-Identifier: Apache-2.0
package api

import (
	"encoding/json"
	"net/http"
	"os"
	"path/filepath"

	"github.com/go-chi/chi/v5"
)

// globalExtensionsDir is the single, shared extensions folder used across every
// project: ~/.pandorabox/extensions. Extensions are installed once and apply to
// all projects (they are not per-project). Returns "" if the home dir can't be
// resolved; the directory is created if missing.
func globalExtensionsDir() string {
	home, err := os.UserHomeDir()
	if err != nil {
		return ""
	}
	dir := filepath.Join(home, ".pandorabox", "extensions")
	_ = os.MkdirAll(dir, 0o755)
	return dir
}

// listExtensions returns every globally-installed extension with its manifest
// (id, name, hooks, permissions) and enable state.
func (s *Server) listExtensions(w http.ResponseWriter, r *http.Request) {
	if s.extMgr == nil {
		writeJSON(w, http.StatusOK, map[string]interface{}{"extensions": []interface{}{}})
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"extensions": s.extMgr.List()})
}

// toggleExtension enables or disables one extension (persisted in its manifest).
func (s *Server) toggleExtension(w http.ResponseWriter, r *http.Request) {
	id := chi.URLParam(r, "id")
	var body struct {
		Enabled bool `json:"enabled"`
	}
	if err := json.NewDecoder(r.Body).Decode(&body); err != nil {
		writeError(w, http.StatusBadRequest, "invalid body")
		return
	}
	if s.extMgr == nil {
		writeError(w, http.StatusNotFound, "no extensions loaded")
		return
	}
	if err := s.extMgr.SetEnabled(id, body.Enabled); err != nil {
		writeError(w, http.StatusNotFound, "extension not found")
		return
	}
	s.publishProxyStatus()
	writeJSON(w, http.StatusOK, map[string]interface{}{"id": id, "enabled": body.Enabled})
}

// reloadExtensions rescans the global extensions directory.
func (s *Server) reloadExtensions(w http.ResponseWriter, r *http.Request) {
	if s.extMgr == nil {
		writeJSON(w, http.StatusOK, map[string]interface{}{"extensions": []interface{}{}})
		return
	}
	if err := s.extMgr.LoadDir(globalExtensionsDir()); err != nil {
		writeError(w, http.StatusInternalServerError, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"extensions": s.extMgr.List()})
}
