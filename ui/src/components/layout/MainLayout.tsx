import { Outlet } from 'react-router-dom'
import { Sidebar } from './Sidebar'
import { ConsolePanel } from '@/components/console/ConsolePanel'
import { useWebSocket } from '@/hooks/useWebSocket'
import { useKeyboardShortcuts } from '@/hooks/useKeyboardShortcuts'
import { useTeamSync } from '@/hooks/useTeamSync'
import { useEffect, useRef } from 'react'
import { api } from '@/api/client'
import { useProxyStore } from '@/store/proxy'
import { useReplayQueueStore } from '@/store/replayQueue'
import { useFlowsStore } from '@/store/flows'
import { useConsoleStore } from '@/store/console'
import { Toaster } from 'sonner'
import { SelectionConverterPopup } from './SelectionConverterPopup'
import { AppTitleBar } from './WindowChrome'

export function MainLayout() {
  useWebSocket()
  useKeyboardShortcuts()
  useTeamSync()
  const setStatus = useProxyStore((s) => s.setStatus)
  const syncProject = useProxyStore((s) => s.syncProject)
  const setReplayProject = useReplayQueueStore((s) => s.setActiveProject)
  const setFlows = useFlowsStore((s) => s.setFlows)
  const toggleConsole = useConsoleStore((s) => s.toggle)
  const debounceRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const filtersRef = useRef(useProxyStore.getState().filters)

  // Load project on mount; point the persisted replay queue at this project.
  useEffect(() => {
    api.project.get().then((p) => {
      syncProject(p)
      setFlows(p.flows ?? [])
      setReplayProject(p.path)
    }).catch(console.error)
  }, [syncProject, setFlows, setReplayProject])

  // Poll proxy status
  useEffect(() => {
    api.proxy.status().then(setStatus).catch(console.error)
    const t = setInterval(() => {
      api.proxy.status().then(setStatus).catch(console.error)
    }, 5000)
    return () => clearInterval(t)
  }, [setStatus])

  // Debounce filter changes → save to project.json
  useEffect(() => {
    const unsub = useProxyStore.subscribe((state) => {
      const f = state.filters
      if (f === filtersRef.current) return
      filtersRef.current = f
      if (debounceRef.current) clearTimeout(debounceRef.current)
      debounceRef.current = setTimeout(() => {
        api.project.update({ filters: f }).catch(console.error)
      }, 500)
    })
    return () => {
      unsub()
      if (debounceRef.current) clearTimeout(debounceRef.current)
    }
  }, [])

  // Backtick toggles console
  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (e.key === '`' && !e.ctrlKey && !e.metaKey && !e.altKey) {
        const tag = (e.target as HTMLElement).tagName
        if (tag === 'INPUT' || tag === 'TEXTAREA' || (e.target as HTMLElement).isContentEditable) return
        toggleConsole()
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [toggleConsole])

  return (
    <div className="pb-window flex flex-col h-screen bg-background text-foreground overflow-hidden">
      {/* Custom header for the frameless shell (renders nothing in a browser). */}
      <AppTitleBar />
      <div className="flex flex-1 min-h-0 overflow-hidden">
        <Sidebar />
        <main className="flex-1 overflow-hidden">
          <Outlet />
        </main>
        <ConsolePanel />
        <SelectionConverterPopup />
        <Toaster position="bottom-right" theme="dark" richColors />
      </div>
    </div>
  )
}
