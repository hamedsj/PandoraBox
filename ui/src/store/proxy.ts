import { create } from 'zustand'
import type { Request, ProxyStatus, ProjectInfo, FilterConfig, WebSocketFrame, InterceptQueueItem } from '@/api/client'

export type { FilterConfig }

export type RequestFilters = FilterConfig

const defaultHiddenExtensions = [
  'js',
  'gif',
  'jpg',
  'png',
  'css',
  'woff',
  'woff2',
  'svg',
  'json',
  'map',
  'fnt',
  'ogg',
  'jpeg',
  'img',
  'exe',
  'mp4',
  'flv',
  'pdf',
  'doc',
  'ogv',
  'webm',
  'wmv',
  'webp',
  'mov',
  'mp3',
  'm4a',
  'm4p',
  'ppt',
  'pptx',
  'scss',
  'tif',
  'tiff',
  'ttf',
  'otf',
  'bmp',
  'ico',
  'eot',
  'htc',
  'swf',
  'rtf',
  'image',
  'rf',
  'txt',
  'ml',
  'ip',
] as const

export const defaultHiddenExtensionsCSV = defaultHiddenExtensions.join(', ')

function sameJSON(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b)
}

function mergeProject(current: ProjectInfo | null, next: ProjectInfo): ProjectInfo {
  if (!current || current.path !== next.path) {
    return next
  }

  return {
    ...next,
    proxy: sameJSON(current.proxy, next.proxy) ? current.proxy : next.proxy,
    filters: sameJSON(current.filters, next.filters) ? current.filters : next.filters,
    scope: sameJSON(current.scope, next.scope) ? current.scope : next.scope,
    mcp_status: sameJSON(current.mcp_status, next.mcp_status) ? current.mcp_status : next.mcp_status,
    match_replace: sameJSON(current.match_replace, next.match_replace) ? current.match_replace : next.match_replace,
    middleware: sameJSON(current.middleware, next.middleware) ? current.middleware : next.middleware,
    flows: sameJSON(current.flows, next.flows) ? current.flows : next.flows,
    converter: sameJSON(current.converter, next.converter) ? current.converter : next.converter,
  }
}

interface ProxyStore {
  // Status
  status: ProxyStatus | null
  setStatus: (s: ProxyStatus) => void

  // Project
  project: ProjectInfo | null
  setProject: (p: ProjectInfo) => void
  syncProject: (p: ProjectInfo) => void

  // Traffic
  requests: Request[]
  selectedRequestId: number | null
  setRequests: (reqs: Request[]) => void
  prependRequest: (req: Request) => void
  updateRequest: (req: Request) => void
  removeRequest: (id: number) => void
  removeRequests: (ids: number[]) => void
  clearRequests: () => void
  setSelectedRequestId: (id: number | null) => void

  // Intercept
  interceptQueue: InterceptQueueItem[]
  setInterceptQueue: (queue: InterceptQueueItem[]) => void

  // Filters (sourced from project.json, not localStorage)
  filters: RequestFilters
  setFilters: (f: Partial<RequestFilters>) => void
  resetFilters: () => void

  // WebSocket frames keyed by session_id
  wsFrames: Map<number, WebSocketFrame[]>
  appendWsFrame: (frame: WebSocketFrame) => void
  clearWsFrames: (sessionId: number) => void
}

export const defaultFilters: RequestFilters = {
  search: '',
  method: '',
  host: '',
  extensionShow: '',
  extensionHide: defaultHiddenExtensionsCSV,
  contentTypeShow: '',
  contentTypeHide: '',
  statusCodes: [],
  negativeSearch: false,
  caseInsensitive: true,
  useRegex: false,
  searchScope: [],
  inScopeOnly: true,
}

// Memory guard: the backend (SQLite) is the source of truth and the inspector
// re-fetches full detail on demand. The in-memory list keeps the (small)
// request body + headers, but never the `raw` wire-bytes duplicate, nor the
// response body — which is the real hog (JS bundles, images, API payloads) and
// made the heap grow with payload *volume*. In-memory size now scales with
// request *count*.
//
// res.body search still works project-wide: it is routed to the backend
// `/requests/grep` endpoint (see useBodySearch), which greps decoded response
// bodies in SQLite rather than the in-memory window. req.body stays searchable
// client-side (the request body is kept).
const MAX_REQUESTS = 2000
const MAX_WS_FRAMES = 4000
function stripHeavy<T extends Record<string, any>>(req: T): T {
  if (!req) return req
  const r: any = { ...req, raw: undefined }
  if (r.response) r.response = { ...r.response, raw: undefined, body: undefined }
  return r
}


export const useProxyStore = create<ProxyStore>((set) => ({
  status: null,
  setStatus: (s) => set({ status: s }),

  project: null,
  setProject: (p) => set((state) => ({
    project: mergeProject(state.project, p),
    // Reset filters only when switching to a different project (path changed or initial load).
    // Same-project updates (scope rules, settings, etc.) must not wipe the user's active filters.
    ...(state.project?.path !== p.path ? { filters: p.filters } : {}),
  })),
  syncProject: (p) => set((state) => ({
    project: mergeProject(state.project, p),
    ...(state.project?.path !== p.path ? { filters: p.filters } : {}),
  })),

  requests: [],
  selectedRequestId: null,
  setRequests: (requests) => set({ requests: requests.map(stripHeavy) }),
  prependRequest: (req) =>
    set((state) => ({ requests: [stripHeavy(req), ...state.requests].slice(0, MAX_REQUESTS) })),
  updateRequest: (req) =>
    set((state) => ({
      requests: state.requests.map((existing) => existing.id === req.id ? stripHeavy(req) : existing),
    })),
  removeRequest: (id) =>
    set((state) => ({
      requests: state.requests.filter((req) => req.id !== id),
      selectedRequestId: state.selectedRequestId === id ? null : state.selectedRequestId,
    })),
  removeRequests: (ids) =>
    set((state) => {
      const idSet = new Set(ids)
      return {
        requests: state.requests.filter((req) => !idSet.has(req.id)),
        selectedRequestId: state.selectedRequestId != null && idSet.has(state.selectedRequestId) ? null : state.selectedRequestId,
      }
    }),
  clearRequests: () => set({ requests: [], selectedRequestId: null, wsFrames: new Map() }),
  setSelectedRequestId: (id) => set({ selectedRequestId: id }),

  interceptQueue: [],
  setInterceptQueue: (queue) => set({ interceptQueue: queue }),

  filters: defaultFilters,
  setFilters: (f) => set((state) => ({ filters: { ...state.filters, ...f } })),
  resetFilters: () => set({ filters: defaultFilters }),

  wsFrames: new Map(),
  appendWsFrame: (frame) =>
    set((state) => {
      const existing = state.wsFrames.get(frame.session_id) ?? []
      const updated = new Map(state.wsFrames)
      updated.set(frame.session_id, [...existing, frame].slice(-MAX_WS_FRAMES))
      return { wsFrames: updated }
    }),
  clearWsFrames: (sessionId) =>
    set((state) => {
      const updated = new Map(state.wsFrames)
      updated.delete(sessionId)
      return { wsFrames: updated }
    }),
}))
