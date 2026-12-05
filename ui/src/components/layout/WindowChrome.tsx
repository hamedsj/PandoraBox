import { Minus, Square, X } from 'lucide-react'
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

/** Minimize / maximize / close buttons. Renders nothing outside the shell. */
export function WindowControls({ showMaximize = true, className }: { showMaximize?: boolean; className?: string }) {
  const el = shellBridge()
  if (!el) return null
  const stop = (e: React.MouseEvent) => e.stopPropagation()
  return (
    <div className={cn('flex items-center gap-1', className)} onMouseDown={stop}>
      <button
        aria-label="Minimize"
        onClick={() => el.minimizeWindow?.()}
        className="flex h-6 w-6 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
      >
        <Minus size={13} />
      </button>
      {showMaximize && (
        <button
          aria-label="Maximize"
          onClick={() => el.maximizeWindow?.()}
          className="flex h-6 w-6 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
        >
          <Square size={11} />
        </button>
      )}
      <button
        aria-label="Close"
        onClick={() => el.closeWindow?.()}
        className="flex h-6 w-6 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-red-500/90 hover:text-white"
      >
        <X size={14} />
      </button>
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
      className="flex h-8 shrink-0 items-center justify-end border-b border-border bg-card px-2 select-none"
    >
      <WindowControls showMaximize />
    </div>
  )
}
