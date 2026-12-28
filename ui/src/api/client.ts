const BASE = '/api'

// Per-launch API token, injected into index.html by the Go server. Required on
// every /api and /ws request. Same-origin only, so a cross-origin page can
// neither read it nor reach the API.
const API_TOKEN: string = (typeof window !== 'undefined' && (window as any).__PB_TOKEN) || ''
export function apiToken(): string { return API_TOKEN }
function authHeaders(extra?: Record<string, string>): Record<string, string> {
  return { ...(API_TOKEN ? { 'X-Pandora-Token': API_TOKEN } : {}), ...(extra || {}) }
}

export interface FilterConfig {
  search: string
  method: string
  host: string
  extensionShow: string
  extensionHide: string
  contentTypeShow: string
  contentTypeHide: string
  statusCodes: string[]
  negativeSearch: boolean
  caseInsensitive: boolean
  useRegex: boolean
  searchScope: string[]
  inScopeOnly: boolean
}

export interface ScopeRule {
  enabled: boolean
  pattern_type: 'exact' | 'contains' | 'wildcard' | 'regex'
  host: string
  path: string
}

export interface ScopeConfig {
  enabled: boolean
  include_rules: ScopeRule[]
  exclude_rules: ScopeRule[]
}

export interface MatchReplaceRule {
  id: number
  enabled: boolean
  name?: string
  target: 'req-url' | 'req-header' | 'req-body' | 'res-header' | 'res-body'
  is_regex: boolean
  match: string
  replace: string
}

export interface MiddlewareNodePos {
  x: number
  y: number
}

export interface MiddlewareNode {
  id: string
  type: 'request' | 'response' | 'ws_c2s' | 'ws_s2c'
  name: string
  enabled: boolean
  code: string
  position: MiddlewareNodePos
}

export interface MiddlewareEdge {
  id: string
  source: string
  target: string
}

export interface MiddlewareConfig {
  enabled: boolean
  nodes: MiddlewareNode[]
  edges: MiddlewareEdge[]
}

export interface FlowStep {
  id: string
  type: 'request' | 'process'
  name?: string
  raw?: string  // base64-encoded raw HTTP
  code?: string // Python code
}

export interface Flow {
  id: string
  name: string
  steps: FlowStep[]
  variables?: Record<string, string>
}

export interface ConvertStep {
  id: string
  algorithm: string
  enabled: boolean
}

export interface ConvertStack {
  id: string
  name: string
  steps: ConvertStep[]
}

export interface ConverterConfig {
  stacks: ConvertStack[]
}

export interface ConverterAlgorithm {
  id: string
  label: string
  kind: 'decode' | 'encode' | 'hash' | 'transform'
}

export interface ProjectInfo {
  name: string
  path: string
  is_temp: boolean
  proxy: { port: number; intercept_enabled: boolean; upstream_url?: string }
  filters: FilterConfig
  scope: ScopeConfig
  mcp_disabled: boolean
  mcp_port?: number
  mcp_status: MCPStatus
  match_replace: MatchReplaceRule[]
  middleware: MiddlewareConfig
  flows: Flow[]
  converter: ConverterConfig
}

export interface MCPStatus {
  running: boolean
  access_enabled: boolean
  port: number
  transport: string
  endpoint: string
  legacy_sse_endpoint?: string
  last_error?: string
}

// Server-side (MCP-started) Collaborator session, surfaced through
// /api/collaborator/sessions and WebSocket events. The browser-managed
// Collaborator sessions live in the local store and are not part of this shape.
export interface ServerCollaboratorSession {
  session_id: string
  server: string
  correlation_id: string
  url: string
  started_at: string
  interaction_count: number
}

export interface InterceptFilter {
  host: string
  method: string
  path: string
  packet: 'both' | 'request' | 'response'
}

export interface InterceptQueueItem {
  request_id: number
  kind: 'request' | 'response'
  raw: string // base64 raw HTTP packet (request or response)
  request: Request
}

export interface RecentProject {
  path: string
  name: string
  exists: boolean
}

export interface Request {
  id: number
  method: string
  scheme: string
  host: string
  path: string
  query: string
  headers: string
  body: string | number[] | null
  raw?: string | null
  timestamp: string
  tags: string
  user_id: string // team member who captured this; empty string = local user
  response?: Response
}

// ── Organizer types ───────────────────────────────────────────────────────────

export type OrganizerColor = 'teal' | 'blue' | 'purple' | 'indigo' | 'pink' | 'red' | 'orange' | 'yellow' | 'green' | 'cyan'
export type OrganizerIcon = 'Folder' | 'FolderOpen' | 'Star' | 'Bookmark' | 'Flag' | 'Target' | 'Zap' | 'Shield' | 'Bug' | 'FlaskConical' | 'Lock' | 'Globe' | 'Code' | 'Database' | 'Server'

export interface OrganizerFolder {
  id: number
  parent_id: number | null
  name: string
  color: OrganizerColor
  icon: OrganizerIcon
  note: string
  sort_order: number
  created_at: string
  updated_at: string
  children?: OrganizerFolder[]
  items?: OrganizerItem[]
}

export interface OrganizerItem {
  id: number
  folder_id: number
  request_id: number
  note: string
  sort_order: number
  created_at: string
  updated_at: string
  request?: Request
}

// ── Team types ────────────────────────────────────────────────────────────────

export type AccentColor =
  | 'teal' | 'blue' | 'purple' | 'indigo' | 'pink'
  | 'red'  | 'orange' | 'yellow' | 'green' | 'cyan'

export interface TeamMember {
  user_id: string
  display_name: string
  color: AccentColor
  online: boolean
}

export interface TeamStatus {
  enabled: boolean
  connected: boolean
  status: 'connected' | 'connecting' | 'disconnected'
  server_url: string
  members: TeamMember[]
}

export interface AdminStatus {
  uptime_seconds: number
  team_port: number
  api_port: number
  team_name: string
  member_count: number
  members: TeamMember[]
  data_dir: string
  config_version: number
}

export interface AdminMember extends TeamMember {
  request_count: number
}

export interface Response {
  id: number
  request_id: number
  status_code: number
  status_text: string
  proto?: string
  headers: string
  body: string | number[] | null
  raw?: string | null
  duration_ms: number
  size_bytes: number
  timestamp: string
}

export interface Extension {
  id: string
  name: string
  version: string
  description?: string
  hooks: string[]
  permissions?: string[]
  enabled: boolean
}

export interface Replay {
  id: number
  origin_request_id: number | null
  request_id: number
  response_id: number | null
  status: string
  error: string
  created_at: string
  request?: Request
  response?: Response
}

export interface WebSocketFrame {
  id: number
  session_id: number
  direction: 'c2s' | 's2c'
  opcode: number // 1=text, 2=binary, 8=close, 9=ping, 10=pong
  fin: number
  payload: string | null // base64-encoded unmasked payload
  length: number         // original size before any truncation
  truncated: boolean
  timestamp: string
}

export interface WebSocketSession {
  id: number
  request_id: number
  created_at: string
  closed_at: string | null
}

export interface ProxyStatus {
  running: boolean
  port: number
  intercept_enabled: boolean
  request_count: number
  queue_length: number
}

async function get<T>(path: string, params?: Record<string, string | number>): Promise<T> {
  const url = new URL(BASE + path, window.location.origin)
  if (params) {
    Object.entries(params).forEach(([k, v]) => {
      if (v !== undefined && v !== '') url.searchParams.set(k, String(v))
    })
  }
  const res = await fetch(url.toString(), { headers: authHeaders() })
  if (!res.ok) throw new Error(await res.text())
  return res.json() as Promise<T>
}

async function post<T>(path: string, body?: unknown): Promise<T> {
  const res = await fetch(BASE + path, {
    method: 'POST',
    headers: authHeaders({ 'Content-Type': 'application/json' }),
    body: body ? JSON.stringify(body) : undefined,
  })
  if (!res.ok) throw new Error(await res.text())
  return res.json() as Promise<T>
}

async function put<T>(path: string, body?: unknown): Promise<T> {
  const res = await fetch(BASE + path, {
    method: 'PUT',
    headers: authHeaders({ 'Content-Type': 'application/json' }),
    body: body ? JSON.stringify(body) : undefined,
  })
  if (!res.ok) throw new Error(await res.text())
  return res.json() as Promise<T>
}

async function del<T>(path: string): Promise<T> {
  const res = await fetch(BASE + path, { method: 'DELETE', headers: authHeaders() })
  if (!res.ok) throw new Error(await res.text())
  return res.json() as Promise<T>
}

export const api = {
  // Decompress a base64 body using the Go backend (Brotli/zstd/gzip/deflate).
  // Lets the browser UI read encodings the platform's DecompressionStream can't.
  decode: async (data: string, encoding: string): Promise<{ base64: string }> => {
    const res = await fetch(BASE + '/decode', {
      method: 'POST',
      headers: authHeaders({ 'Content-Type': 'application/json' }),
      body: JSON.stringify({ data, encoding }),
    })
    if (!res.ok) {
      let msg = await res.text()
      try { msg = (JSON.parse(msg) as { error?: string }).error || msg } catch { /* keep raw text */ }
      throw new Error(msg)
    }
    return res.json() as Promise<{ base64: string }>
  },
  proxy: {
    status: () => get<ProxyStatus>('/proxy/status'),
    start: () => post<{ success: boolean; port: number }>('/proxy/start'),
    stop: () => post<{ success: boolean }>('/proxy/stop'),
    config: (body: { intercept_enabled?: boolean }) => put('/proxy/config', body),
  },
  requests: {
    list: (params?: {
      host?: string
      method?: string
      search?: string
      status_min?: number
      status_max?: number
      limit?: number
      offset?: number
      before_id?: number
    }) => get<{ requests: Request[]; total: number }>('/requests', params as Record<string, string | number>),
    get: (id: number) => get<Request>(`/requests/${id}`),
    // Server-side body search over decoded request/response bodies in SQLite.
    // Used by the History search when a body scope is active, since bodies are
    // no longer held in the in-memory list.
    grep: (params: {
      q: string
      scope?: 'request' | 'response' | 'both'
      regex?: boolean
      case?: boolean
      host?: string
      method?: string
      limit?: number
    }) => {
      const query: Record<string, string | number> = { q: params.q }
      if (params.scope) query.scope = params.scope
      if (params.regex) query.regex = 'true'
      if (params.case) query.case = 'true'
      if (params.host) query.host = params.host
      if (params.method) query.method = params.method
      if (params.limit) query.limit = params.limit
      return get<{ count: number; matches: Array<{ id: number; where: string; snippet: string }> }>(
        '/requests/grep',
        query,
      )
    },
    delete: (id: number) => del(`/requests/${id}`),
    updateTags: (id: number, tags: string[]) => put<Request>(`/requests/${id}/tags`, { tags }),
    deleteBulk: (ids: number[]) => post<{ success: boolean; deleted_ids: number[] }>('/requests/delete-bulk', { ids }),
    clear: () => post<{ success: boolean }>('/requests/clear'),
    wsFrames: (id: number) =>
      get<{ session: WebSocketSession | null; frames: WebSocketFrame[] | null }>(`/requests/${id}/ws-frames`),
  },
  extensions: {
    list: () => get<{ extensions: Extension[] }>('/extensions'),
    reload: () => post<{ extensions: Extension[] }>('/extensions/reload'),
    toggle: (id: string, enabled: boolean) =>
      post<{ id: string; enabled: boolean }>(`/extensions/${id}/toggle`, { enabled }),
  },
  intercept: {
    queue: () => get<{ queue: InterceptQueueItem[] }>('/intercept/queue'),
    toggle: (enabled: boolean) => put<{ enabled: boolean }>('/intercept/toggle', { enabled }),
    forward: (id: number) => post<{ success: boolean }>(`/intercept/forward/${id}`),
    forwardAll: () => post<{ forwarded: number }>('/intercept/forward-all'),
    dropAll: () => post<{ dropped: number }>('/intercept/drop-all'),
    drop: (id: number) => post<{ success: boolean }>(`/intercept/drop/${id}`),
    modify: (id: number, raw: string) => post<{ success: boolean }>(`/intercept/modify/${id}`, { raw }),
    getFilter: () => get<InterceptFilter>('/intercept/filter'),
    setFilter: (filter: InterceptFilter) => put<InterceptFilter>('/intercept/filter', filter),
  },
  replay: {
    // Abortable so the UI can offer a Cancel button on a slow/hung upstream.
    create: async (
      body: {
        request_id: number
        modified_headers?: Record<string, string>
        modified_body?: number[]
        modified_url?: string
        raw?: string
        scheme?: string
      },
      signal?: AbortSignal,
    ): Promise<Replay> => {
      const res = await fetch(BASE + '/replay', {
        method: 'POST',
        headers: authHeaders({ 'Content-Type': 'application/json' }),
        body: JSON.stringify(body),
        signal,
      })
      if (!res.ok) throw new Error(await res.text())
      return res.json() as Promise<Replay>
    },
    get: (id: number) => get<Replay>(`/replay/${id}`),
    list: (params?: { limit?: number; offset?: number }) =>
      get<{ replays: Replay[]; total: number }>('/replays', params as Record<string, string | number>),
  },
  ca: {
    certUrl: () => BASE + '/ca/cert' + (API_TOKEN ? '?token=' + encodeURIComponent(API_TOKEN) : ''),
  },
  mcp: {
    status: () => get<MCPStatus>('/mcp/status'),
  },
  project: {
    get: () => get<ProjectInfo>('/project'),
    update: (body: { name?: string; proxy?: ProjectInfo['proxy']; filters?: FilterConfig; scope?: ScopeConfig; mcp_disabled?: boolean; mcp_port?: number; match_replace?: MatchReplaceRule[]; middleware?: MiddlewareConfig; flows?: Flow[]; converter?: ConverterConfig }) =>
      put<ProjectInfo>('/project', body),
    saveAs: (path: string, name?: string) => post<ProjectInfo>('/project/save-as', { path, name }),
    recent: () => get<RecentProject[]>('/project/recent'),
    tempPath: () => get<{ path: string }>('/project/temp-path'),
    config: (path: string) => get<{ name: string; proxy_port: number; mcp_port: number }>('/project/config', { path }),
    removeRecent: (path: string) => post<{ success: boolean }>('/project/recent/remove', { path }),
    open: (path: string) => post<ProjectInfo>('/project/open', { path }),
    new: (path: string, name: string) => post<ProjectInfo>('/project/new', { path, name }),
  },
  flows: {
    exec: (body: {
      code: string
      response: { status: number; headers: Record<string, string>; body: string }
      variables: Record<string, string>
    }) => post<{ variables: Record<string, string>; error: string }>('/flows/exec', body),
  },
  converter: {
    get: () => get<{ config: ConverterConfig; algorithms: ConverterAlgorithm[] }>('/converter'),
    update: (config: ConverterConfig) => put<{ config: ConverterConfig; algorithms: ConverterAlgorithm[] }>('/converter', { config }),
    transform: (body: { input: string; algorithm: string }) => post<{ output: string }>('/converter/transform', body),
    runStack: (body: { input: string; stack_id?: string; stack?: ConvertStack }) => post<{ output: string; stack: ConvertStack }>('/converter/stack/run', body),
  },
  // MCP-started Collaborator sessions. The browser-managed Collaborator stays
  // entirely client-side; these endpoints expose what an agent started.
  collaborator: {
    listSessions: () => get<{ sessions: ServerCollaboratorSession[] }>('/collaborator/sessions'),
    getInteractions: (id: string) =>
      get<{ session_id: string; interactions: unknown[]; count: number }>(`/collaborator/sessions/${encodeURIComponent(id)}/interactions`),
  },
  team: {
    status: () => get<TeamStatus>('/team/status'),
    connect: (body: { server_url: string; password: string; display_name?: string }) =>
      post<{ success: boolean; status: string }>('/team/connect', body),
    disconnect: () => post<{ success: boolean }>('/team/disconnect'),
  },
  organizer: {
    listFolders: () => get<{ folders: OrganizerFolder[]; flat: OrganizerFolder[] }>('/organizer/folders'),
    createFolder: (body: { name?: string; color?: string; icon?: string; note?: string; parent_id?: number | null; sort_order?: number }) =>
      post<OrganizerFolder>('/organizer/folders', body),
    getFolder: (id: number) => get<OrganizerFolder>(`/organizer/folders/${id}`),
    updateFolder: (id: number, body: Partial<{ name: string; color: string; icon: string; note: string; parent_id: number | null; sort_order: number }>) =>
      put<OrganizerFolder>(`/organizer/folders/${id}`, body),
    deleteFolder: (id: number) => del<{ success: boolean }>(`/organizer/folders/${id}`),
    reorderFolders: (updates: Array<{ id: number; sort_order: number }>) =>
      put<{ success: boolean }>('/organizer/folders/reorder', { updates }),
    addItem: (folderId: number, body: { request_id: number; note?: string; sort_order?: number }) =>
      post<OrganizerItem>(`/organizer/folders/${folderId}/items`, body),
    listItems: (folderId: number) => get<{ items: OrganizerItem[] }>(`/organizer/folders/${folderId}/items`),
    updateItem: (id: number, body: Partial<{ note: string; sort_order: number }>) =>
      put<OrganizerItem>(`/organizer/items/${id}`, body),
    removeItem: (id: number) => del<{ success: boolean }>(`/organizer/items/${id}`),
    reorderItems: (folderId: number, updates: Array<{ id: number; sort_order: number }>) =>
      put<{ success: boolean }>(`/organizer/folders/${folderId}/items/reorder`, { updates }),
    getRequestFolders: (requestId: number) => get<{ folder_ids: number[] }>(`/organizer/request/${requestId}/folders`),
  },
  admin: {
    status: () => get<AdminStatus>('/admin/status'),
    listMembers: () => get<AdminMember[]>('/admin/members'),
    kickMember: (userId: string) => post<{ success: boolean }>(`/admin/members/${userId}/kick`),
    updateConfig: (body: {
      team_name?: string
      max_members?: number
      team_port?: number
      api_port?: number
    }) => put<{ success: boolean; config: object }>('/admin/config', body),
    setPassword: (newPassword: string) =>
      post<{ success: boolean }>('/admin/password', { new_password: newPassword }),
    exportProjectUrl: () => BASE + '/admin/project/export',
    restartServer: () => post<{ restarting: boolean }>('/admin/server/restart'),
    migrateData: (newDataDir: string) =>
      post<{ success: boolean; new_data_dir: string }>('/admin/project/migrate', { new_data_dir: newDataDir }),
  },
}
