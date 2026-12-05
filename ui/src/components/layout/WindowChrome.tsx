import { cn } from '@/lib/utils'

// Custom window chrome for the frameless native shell. The shell hides the OS
// title bar, so the web UI draws the window controls and provides a draggable
// region. In a plain browser (no shell bridge) none of this renders, so the UI
// is unchanged there.

function shellBridge(): any | null {
  const el = (window as any).electron
  return el && typeof el.closeWindow === 'function' ? el : null
}

export function isShell(): boolean {
  return shellBridge() !== null
}

// Starts a native window drag. Used as the title bar's onMouseDown so the user
// can move the frameless window by its header.
export function startWindowDrag(e: React.MouseEvent) {
  if (e.button !== 0) return
  const el = shellBridge()
  // Don't start a drag when the press began on an interactive control.
  if ((e.target as HTMLElement).closest('button, a, input, [role="button"]')) return
  el?.startDrag?.()
}

/**
 * macOS-style traffic-light window controls, left-to-right: close (red),
 * minimize (yellow), maximize (green). Glyphs appear on hover of the group, as
 * on macOS. Renders nothing outside the shell.
 */
export function WindowControls({ showMaximize = true, className }: { showMaximize?: boolean; className?: string }) {
  const el = shellBridge()
  if (!el) return null
  const stop = (e: React.MouseEvent) => e.stopPropagation()
  const dot = 'group/light flex h-[15px] w-[15px] items-center justify-center rounded-full border border-black/10 active:brightness-90'
  const glyph = 'font-semibold leading-none text-black/55 opacity-0 transition-opacity group-hover/traffic:opacity-100'
  return (
    <div className={cn('group/traffic flex items-center gap-[9px]', className)} onMouseDown={stop}>
      <button aria-label="Close" onClick={() => el.closeWindow?.()} className={cn(dot, 'bg-[#ff5f57]')}>
        <span className={cn(glyph, 'text-[10px]')}>✕</span>
      </button>
      <button aria-label="Minimize" onClick={() => el.minimizeWindow?.()} className={cn(dot, 'bg-[#febc2e]')}>
        <span className={cn(glyph, 'text-[12px] -mt-px')}>−</span>
      </button>
      {showMaximize && (
        <button aria-label="Maximize" onClick={() => el.maximizeWindow?.()} className={cn(dot, 'bg-[#28c840]')}>
          <span className={cn(glyph, 'text-[11px]')}>+</span>
        </button>
      )}
    </div>
  )
}

/**
 * The app's custom header bar (replaces the native macOS title bar). Slim,
 * draggable, with window controls on the right. Renders nothing in a browser so
 * the served UI keeps its original layout.
 */
export function AppTitleBar() {
  if (!isShell()) return null
  return (
    <div
      onMouseDown={startWindowDrag}
      onDoubleClick={() => shellBridge()?.maximizeWindow?.()}
      className="flex h-8 shrink-0 items-center justify-start border-b border-border bg-card pl-3 pr-2 select-none"
    >
      <WindowControls showMaximize />
    </div>
  )
}
