import { useEffect, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { FolderPlus, FolderOpen, X } from 'lucide-react'
import { api } from '@/api/client'
import { cn } from '@/lib/utils'
import { WindowControls, startWindowDrag } from '@/components/layout/WindowChrome'

// Startup project chooser for the native shell. Unlike the Electron launcher
// (which spawned a backend per project over window.launcher), the shell runs a
// single backend, so this is a pure REST client: it lists recent projects, lets
// you open/create one (native folder dialog via the window.electron bridge, with
// a typed-path fallback in a plain browser), switches the running backend to it,
// then enters the app. Reached at /launcher; the shell opens here on start and
// grows the window to full size via window.electron.enterApp() on launch.
//
// The layout fills the window edge-to-edge (no card margin) — the shell sizes a
// small window around exactly this content.

interface Entry {
  path: string
  name: string
  kind: 'current' | 'temp' | 'recent'
}

export function ProjectLauncher() {
  const navigate = useNavigate()
  const [entries, setEntries] = useState<Entry[]>([])
  const [selected, setSelected] = useState<string | null>(null)
  const [newPaths, setNewPaths] = useState<Set<string>>(new Set())
  const [portInput, setPortInput] = useState('8080')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [pathPrompt, setPathPrompt] = useState<null | 'open' | 'new'>(null)
  const [pathInput, setPathInput] = useState('')

  const hasNativeDialogs = typeof (window as any).electron?.openFolder === 'function'

  useEffect(() => {
    load()
  }, [])

  // Pre-fill the proxy-port field from the selected project's saved config (or
  // 8080 for a brand-new project).
  useEffect(() => {
    if (!selected) return
    if (newPaths.has(selected)) { setPortInput('8080'); return }
    api.project.config(selected)
      .then((c) => setPortInput(String(c.proxy_port || 8080)))
      .catch(() => setPortInput('8080'))
  }, [selected]) // eslint-disable-line react-hooks/exhaustive-deps

  async function load() {
    try {
      const [recent, current, temp] = await Promise.all([
        api.project.recent().catch(() => []),
        api.project.get().catch(() => null),
        api.project.tempPath().catch(() => ({ path: '' })),
      ])
      const list: Entry[] = []
      const seen = new Set<string>()
      if (current?.path) {
        list.push({ path: current.path, name: current.name || 'Current', kind: current.path === temp.path ? 'temp' : 'current' })
        seen.add(current.path)
      }
      if (temp.path && !seen.has(temp.path)) {
        list.push({ path: temp.path, name: 'Temporary Project', kind: 'temp' })
        seen.add(temp.path)
      }
      for (const r of recent) {
        if (seen.has(r.path)) continue
        seen.add(r.path)
        list.push({ path: r.path, name: r.name || r.path.split('/').pop() || r.path, kind: 'recent' })
      }
      setEntries(list)
      setSelected((prev) => (prev && list.some((e) => e.path === prev) ? prev : current?.path ?? list[0]?.path ?? null))
    } catch (e) {
      setError(String(e))
    }
  }

  async function enter(path: string, mode: 'open' | 'new', portOverride?: number) {
    setBusy(true)
    setError('')
    try {
      if (mode === 'new') {
        await api.project.new(path, path.split('/').pop() || 'New Project')
      } else {
        await api.project.open(path) // handles the temp path too
      }
      // Apply the chosen proxy port if it differs from the project's saved one.
      if (portOverride && portOverride >= 1 && portOverride <= 65535) {
        const cur = await api.project.get()
        if (cur.proxy && cur.proxy.port !== portOverride) {
          await api.project.update({ proxy: { ...cur.proxy, port: portOverride } })
        }
      }
      // In the native shell, grow the small launcher window to the full app size.
      try { await (window as any).electron?.enterApp?.() } catch { /* ignore */ }
      navigate('/history')
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
      setBusy(false)
    }
  }

  // Launch the selected project with the chosen port.
  function launch() {
    if (!selected) return
    const mode = newPaths.has(selected) ? 'new' : 'open'
    const port = parseInt(portInput, 10)
    enter(selected, mode, Number.isFinite(port) ? port : undefined)
  }

  // Add a folder picked via dialog/typed path to the list and select it (so the
  // port field pre-fills); the user then presses Launch.
  function addEntry(folder: string, mode: 'open' | 'new') {
    setEntries((prev) => (prev.some((e) => e.path === folder) ? prev : [{ path: folder, name: folder.split('/').pop() || folder, kind: 'recent' }, ...prev]))
    if (mode === 'new') setNewPaths((prev) => new Set(prev).add(folder))
    setSelected(folder)
  }

  async function pick(mode: 'open' | 'new') {
    setError('')
    if (hasNativeDialogs) {
      const el = (window as any).electron
      const folder: string | null = mode === 'open' ? await el.openFolder() : await el.newFolder()
      if (folder) addEntry(folder, mode)
    } else {
      setPathInput('')
      setPathPrompt(mode)
    }
  }

  function confirmPath() {
    const p = pathInput.trim()
    if (!p || !pathPrompt) return
    addEntry(p, pathPrompt)
    setPathPrompt(null)
  }

  // Drop a project from the recent list only (files on disk are kept).
  async function removeRecent(e: React.MouseEvent, path: string) {
    e.stopPropagation()
    try { await api.project.removeRecent(path) } catch { /* keep UI responsive */ }
    setEntries((prev) => prev.filter((p) => p.path !== path))
    if (selected === path) setSelected((prevSel) => (prevSel === path ? null : prevSel))
  }

  return (
    <div className="pb-window flex h-screen w-screen flex-col overflow-hidden bg-background text-foreground select-none">
      {/* No header — just a draggable strip carrying the custom window controls
          (macOS-style, top-left). */}
      <div onMouseDown={startWindowDrag} className="flex h-8 shrink-0 items-center justify-start pl-3">
        <WindowControls showMaximize={false} />
      </div>

      {/* Project list — fills the available height */}
      <div className="flex-1 min-h-0 overflow-y-auto px-2 pb-2">
        <p className="px-2 pb-1.5 pt-1 text-[10px] font-bold uppercase tracking-widest text-muted-foreground">Projects</p>
        {entries.length === 0 ? (
          <div className="px-2 py-6 text-center text-sm text-muted-foreground">No recent projects. Create or open one below.</div>
        ) : (
          <div className="space-y-0.5">
            {entries.map((p) => (
              <button
                key={p.path}
                onClick={() => setSelected(p.path)}
                onDoubleClick={() => enter(p.path, newPaths.has(p.path) ? 'new' : 'open')}
                title={p.path}
                className={cn(
                  'group flex w-full items-center gap-2 rounded-lg border-[1.5px] px-3 py-2 text-left text-[13px] transition-all',
                  selected === p.path
                    ? 'border-primary/40 bg-primary/10 font-medium text-foreground'
                    : 'border-transparent text-muted-foreground hover:bg-muted hover:text-foreground',
                )}
              >
                <div className={cn('h-1.5 w-1.5 shrink-0 rounded-full', selected === p.path ? 'bg-primary' : 'bg-border')} />
                <span className="flex-1 truncate">{p.name}</span>
                {p.kind === 'temp' && (
                  <span className={cn('shrink-0 rounded px-[5px] py-[2px] text-[9px] font-bold uppercase tracking-wide', selected === p.path ? 'bg-primary/20 text-primary' : 'bg-muted text-muted-foreground')}>Temp</span>
                )}
                {p.kind === 'current' && (
                  <span className="shrink-0 rounded bg-muted px-[5px] py-[2px] text-[9px] font-bold uppercase tracking-wide text-muted-foreground">Open</span>
                )}
                {p.kind === 'recent' && (
                  <span
                    role="button"
                    aria-label={`Remove ${p.name} from recent projects`}
                    title="Remove from recent (keeps files)"
                    onClick={(e) => removeRecent(e, p.path)}
                    className="flex h-5 w-5 shrink-0 items-center justify-center rounded text-muted-foreground opacity-0 transition-all hover:bg-red-500/20 hover:text-red-400 group-hover:opacity-100"
                  >
                    <X size={11} />
                  </span>
                )}
              </button>
            ))}
          </div>
        )}
      </div>

      {/* Typed-path fallback (browser, no native dialog) */}
      {pathPrompt && (
        <div className="flex items-center gap-2 border-t border-border bg-muted/30 px-2 py-2 shrink-0">
          <input
            autoFocus
            value={pathInput}
            onChange={(e) => setPathInput(e.target.value)}
            onKeyDown={(e) => { if (e.key === 'Enter') confirmPath(); if (e.key === 'Escape') setPathPrompt(null) }}
            placeholder={pathPrompt === 'new' ? 'Absolute path for the new project folder…' : 'Absolute path of the project folder…'}
            className="flex-1 rounded-md border border-border bg-background px-3 py-1.5 text-xs font-mono focus:outline-none focus:ring-1 focus:ring-primary"
          />
          <button onClick={confirmPath} className="rounded-md bg-primary px-3 py-1.5 text-xs font-medium text-primary-foreground hover:opacity-85">{pathPrompt === 'new' ? 'Create' : 'Open'}</button>
          <button onClick={() => setPathPrompt(null)} className="rounded-md p-1.5 text-muted-foreground hover:text-foreground"><X size={14} /></button>
        </div>
      )}

      {/* Actions */}
      <div className="space-y-2 border-t border-border p-2 shrink-0">
        <div className="flex gap-2">
          <button onClick={() => pick('new')} disabled={busy} className="flex flex-1 items-center justify-center gap-2 rounded-lg border border-border bg-muted py-2 text-xs font-medium text-muted-foreground transition-colors hover:bg-card hover:text-foreground disabled:opacity-50">
            <FolderPlus size={14} /> New…
          </button>
          <button onClick={() => pick('open')} disabled={busy} className="flex flex-1 items-center justify-center gap-2 rounded-lg border border-border bg-muted py-2 text-xs font-medium text-muted-foreground transition-colors hover:bg-card hover:text-foreground disabled:opacity-50">
            <FolderOpen size={14} /> Open…
          </button>
        </div>
        <div className="flex items-center gap-2">
          <label className="text-[11px] font-medium text-muted-foreground">Proxy&nbsp;Port</label>
          <input
            type="number"
            min={1}
            max={65535}
            value={portInput}
            onChange={(e) => setPortInput(e.target.value)}
            onKeyDown={(e) => { if (e.key === 'Enter') launch() }}
            className="w-[76px] rounded-md border border-border bg-background px-2 py-1.5 text-xs font-mono text-foreground focus:outline-none focus:ring-1 focus:ring-primary [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none"
          />
          <div className="flex-1" />
          <button onClick={launch} disabled={busy || !selected} className="rounded-lg bg-primary px-6 py-2 text-sm font-semibold text-primary-foreground transition-all hover:opacity-85 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40">
            {busy ? 'Opening…' : 'Launch'}
          </button>
        </div>
      </div>

      {error && <div className="border-t border-red-500/30 bg-red-500/10 px-4 py-2 text-xs text-red-300 shrink-0">{error}</div>}
    </div>
  )
}
