// SPDX-License-Identifier: Apache-2.0
package api

import (
	"encoding/json"
	"net/http"
	"path/filepath"

	"github.com/go-chi/chi/v5"
	"github.com/hamedsj5/pandorabox/internal/project"
)

// extensionsDir is where a project keeps its extensions: <project>/extensions.
func extensionsDir(mgr *project.Manager) string {
	return filepath.Join(mgr.Path(), "extensions")
}

// listExtensions returns every extension loaded for the current project, with
// its manifest (id, name, hooks, permissions) and enable state.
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

// reloadExtensions rescans the current project's extensions directory.
func (s *Server) reloadExtensions(w http.ResponseWriter, r *http.Request) {
	s.projectMu.RLock()
	mgr := s.project
	s.projectMu.RUnlock()
	if s.extMgr == nil || mgr == nil {
		writeJSON(w, http.StatusOK, map[string]interface{}{"extensions": []interface{}{}})
		return
	}
	if err := s.extMgr.LoadDir(extensionsDir(mgr)); err != nil {
		writeError(w, http.StatusInternalServerError, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"extensions": s.extMgr.List()})
}
