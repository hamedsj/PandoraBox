import { api, type MCPStatus } from '@/api/client'
import { useThemeStore, fontFamilyMap, accentColorMap, getAvailableVariants, darkThemeColors, lightThemeColors, type ThemeMode, type FontFamily, type AccentColor, type ThemeVariant, DarkTheme, LightTheme } from '@/store/theme'
import { useShortcutStore } from '@/store/shortcuts'
import { useReplayStore } from '@/store/replay'
import { useProxyStore } from '@/store/proxy'
import { TeamSettings } from '@/components/settings/TeamSettings'
import { shortcutDefinitions, type ShortcutActionId } from '@/shortcuts/actions'
import { eventToShortcut, formatShortcut } from '@/lib/shortcuts'
import { Download, Sun, Moon, Palette, Type, Check, Shield, Server, Globe, LayoutDashboard, Keyboard, RotateCcw, Bot, Users, Blocks, ChevronLeft, ChevronRight } from 'lucide-react'
import type { Extension } from '@/api/client'
import { cn } from '@/lib/utils'
import { copyText } from '@/lib/clipboard'
import { useState, useEffect, useRef } from 'react'
import { toast } from 'sonner'

const accentColors: { value: AccentColor; label: string }[] = [
  { value: 'teal', label: 'Teal' },
  { value: 'blue', label: 'Blue' },
  { value: 'purple', label: 'Purple' },
  { value: 'indigo', label: 'Indigo' },
  { value: 'pink', label: 'Pink' },
  { value: 'red', label: 'Red' },
  { value: 'orange', label: 'Orange' },
  { value: 'yellow', label: 'Yellow' },
  { value: 'green', label: 'Green' },
  { value: 'cyan', label: 'Cyan' },
]

const fontOptions: { value: FontFamily; label: string; description: string }[] = [
  { value: 'system', label: 'System UI', description: 'Operating system default font' },
  { value: 'inter', label: 'Inter', description: 'Clean sans-serif font' },
  { value: 'source-code', label: 'Source Code Pro', description: 'Optimized for code' },
  { value: 'jetbrains', label: 'JetBrains Mono', description: 'Popular developer font' },
  { value: 'fira-code', label: 'Fira Code', description: 'With ligatures support' },
  { value: 'cascadia', label: 'Cascadia Code', description: 'Microsoft designed' },
  { value: 'ibm-plex', label: 'IBM Plex Mono', description: 'IBM\'s open source font' },
  { value: 'roboto-mono', label: 'Roboto Mono', description: 'Google\'s monospace font' },
  { value: 'monospace', label: 'Monospace', description: 'Browser default monospace' },
]

const sampleText = `The quick brown fox jumps over the lazy dog.
1234567890
!@#$%^&*()_+-=[]{}|;:,.<>?

// Sample code
function greet(name) {
  console.log(\`Hello, \${name}!\`);
  return true;
}

const status = {
  code: 200,
  message: "OK"
};`

type SettingsTab = 'appearance' | 'shortcuts' | 'certificate' | 'proxy' | 'mcp' | 'extensions' | 'team'

const SKILL_INSTALL_PROMPT = 'Clone https://github.com/hamedsj/PandoraBox.git (or just the skills/pandorabox-cli folder) into /tmp, install the PandoraBox CLI skill from skills/pandorabox-cli into your skills directory, then remove the cloned folder from /tmp.'

export function SettingsPage() {
  const {
    mode,
    variant,
    fontFamily,
    fontSize,
    editorFontSize,
    accentColor,
    setMode,
    setVariant,
    setFontFamily,
    setFontSize,
    setEditorFontSize,
    setAccentColor,
  } = useThemeStore()
  const shortcutEnabled = useShortcutStore((state) => state.enabled)
  const shortcutBindings = useShortcutStore((state) => state.bindings)
  const setShortcutEnabled = useShortcutStore((state) => state.setEnabled)
  const setShortcutBinding = useShortcutStore((state) => state.setBinding)
  const resetShortcutBindings = useShortcutStore((state) => state.resetBindings)
  const autoContentLength = useReplayStore((state) => state.autoContentLength)
  const setAutoContentLength = useReplayStore((state) => state.setAutoContentLength)
  const project = useProxyStore((state) => state.project)
  const setProject = useProxyStore((state) => state.setProject)

  const [activeTab, setActiveTab] = useState<SettingsTab>('appearance')
  const [mcpTogglePending, setMcpTogglePending] = useState(false)
  const [upstreamURL, setUpstreamURL] = useState(project?.proxy?.upstream_url ?? '')
  const [upstreamSaving, setUpstreamSaving] = useState(false)
  const [upstreamError, setUpstreamError] = useState<string | null>(null)
  const [proxyPort, setProxyPort] = useState(String(project?.proxy?.port ?? 8080))
  const [proxyPortSaving, setProxyPortSaving] = useState(false)
  const [proxyPortMsg, setProxyPortMsg] = useState<{ ok?: string; err?: string } | null>(null)
  const [mcpPort, setMcpPort] = useState(String(project?.mcp_port ?? 9090))
  const [mcpPortSaving, setMcpPortSaving] = useState(false)
  const [mcpPortMsg, setMcpPortMsg] = useState<{ ok?: string; err?: string } | null>(null)
  const [mcpStatus, setMcpStatus] = useState<MCPStatus | null>(project?.mcp_status ?? null)
  const [cliStatus, setCliStatus] = useState<{ installed: boolean; path: string } | null>(null)
  const [cliInstalling, setCliInstalling] = useState(false)
  const [cliManualCommand, setCliManualCommand] = useState<string | null>(null)

  useEffect(() => {
    window.electron?.getCliStatus?.().then(setCliStatus).catch(() => {})
  }, [])

  async function installCli() {
    if (!window.electron?.installCli) return
    setCliInstalling(true)
    setCliManualCommand(null)
    try {
      const result = await window.electron.installCli()
      if (result.ok) {
        setCliStatus({ installed: true, path: result.path ?? '' })
        toast.success(result.restartShell ? 'Installed — restart your terminal to use it' : 'CLI installed')
      } else {
        toast.error(result.error || 'Could not install CLI command')
        if (result.manualCommand) setCliManualCommand(result.manualCommand)
      }
    } finally {
      setCliInstalling(false)
    }
  }

  useEffect(() => {
    setUpstreamURL(project?.proxy?.upstream_url ?? '')
  }, [project?.proxy?.upstream_url])

  useEffect(() => {
    setProxyPort(String(project?.proxy?.port ?? 8080))
  }, [project?.proxy?.port])

  useEffect(() => {
    setMcpPort(String(project?.mcp_port ?? 9090))
  }, [project?.mcp_port])

  useEffect(() => {
    setMcpStatus(project?.mcp_status ?? null)
  }, [project?.mcp_status])

  useEffect(() => {
    let cancelled = false
    let timer: ReturnType<typeof setInterval> | null = null

    const load = async () => {
      try {
        const status = await api.mcp.status()
        if (!cancelled) setMcpStatus(status)
      } catch {
        if (!cancelled) {
          setMcpStatus((current) => current ? { ...current, running: false, last_error: 'Failed to load MCP status' } : null)
        }
      }
    }

    void load()
    timer = setInterval(() => {
      void load()
    }, 5000)

    return () => {
      cancelled = true
      if (timer) clearInterval(timer)
    }
  }, [project?.mcp_port, project?.mcp_disabled])
  const availableVariants = getAvailableVariants(mode)
  const [fontSizeValue, setFontSizeValue] = useState(fontSize.toString())
  const [editorFontSizeValue, setEditorFontSizeValue] = useState(editorFontSize.toString())

  // Get current theme colors for preview
  const currentThemeColors = mode === 'dark'
    ? darkThemeColors[variant as DarkTheme]
    : lightThemeColors[variant as LightTheme]

  const handleFontSizeChange = (value: string) => {
    setFontSizeValue(value)
    setFontSize(parseInt(value, 10))
  }

  const handleEditorFontSizeChange = (value: string) => {
    setEditorFontSizeValue(value)
    setEditorFontSize(parseInt(value, 10))
  }

  async function saveUpstreamProxy() {
    if (!project) return
    setUpstreamSaving(true)
    setUpstreamError(null)
    try {
      const updated = await api.project.update({
        proxy: { ...project.proxy, upstream_url: upstreamURL.trim() || undefined }
      })
      setProject(updated)
    } catch (e: unknown) {
      setUpstreamError(e instanceof Error ? e.message : 'Save failed')
    } finally {
      setUpstreamSaving(false)
    }
  }

  async function saveProxyPort() {
    if (!project) return
    const port = parseInt(proxyPort, 10)
    if (!port || port < 1 || port > 65535) {
      setProxyPortMsg({ err: 'Invalid port number.' })
      return
    }
    setProxyPortSaving(true)
    setProxyPortMsg(null)
    try {
      const updated = await api.project.update({ proxy: { ...project.proxy, port } })
      setProject(updated)
      setProxyPortMsg({ ok: 'Port changed.' })
    } catch (e: unknown) {
      setProxyPortMsg({ err: e instanceof Error ? e.message : 'Save failed' })
    } finally {
      setProxyPortSaving(false)
    }
  }

  async function saveMcpPort() {
    if (!project) return
    const port = parseInt(mcpPort, 10)
    if (!port || port < 1 || port > 65535) {
      setMcpPortMsg({ err: 'Invalid port number.' })
      return
    }
    setMcpPortSaving(true)
    setMcpPortMsg(null)
    try {
      const updated = await api.project.update({ mcp_port: port })
      setProject(updated)
      setMcpStatus(updated.mcp_status)
      setMcpPortMsg({ ok: 'Port changed.' })
    } catch (e: unknown) {
      setMcpPortMsg({ err: e instanceof Error ? e.message : 'Save failed' })
    } finally {
      setMcpPortSaving(false)
    }
  }

  const mcpHealthTone = !mcpStatus?.running
    ? 'border-red-500/30 bg-red-500/10 text-red-300'
    : !mcpStatus.access_enabled
      ? 'border-amber-500/30 bg-amber-500/10 text-amber-200'
      : 'border-emerald-500/30 bg-emerald-500/10 text-emerald-300'
  const mcpHealthLabel = !mcpStatus?.running
    ? 'Offline'
    : !mcpStatus.access_enabled
      ? 'Listening, access disabled'
      : 'Ready'
  const mcpEndpoint = mcpStatus?.endpoint || `http://localhost:${mcpPort}/mcp`
  const legacySSEEndpoint = mcpStatus?.legacy_sse_endpoint || `http://localhost:${mcpPort}/sse`

  return (
    <div className="p-6 max-w-4xl mx-auto space-y-6 overflow-auto h-full">
      <h1 className="text-lg font-semibold">Settings</h1>

      {/* Tabs — single row; when they don't all fit, chevron arrows scroll the
          strip left/right instead of overflowing the page. */}
      <ScrollableTabs activeKey={activeTab}>
        <TabButton
          icon={Palette}
          label="Appearance"
          active={activeTab === 'appearance'}
          onClick={() => setActiveTab('appearance')}
        />
        <TabButton
          icon={Keyboard}
          label="Shortcuts"
          active={activeTab === 'shortcuts'}
          onClick={() => setActiveTab('shortcuts')}
        />
        <TabButton
          icon={Shield}
          label="Certificate"
          active={activeTab === 'certificate'}
          onClick={() => setActiveTab('certificate')}
        />
        <TabButton
          icon={Server}
          label="Proxy"
          active={activeTab === 'proxy'}
          onClick={() => setActiveTab('proxy')}
        />
        <TabButton
          icon={Bot}
          label="Agent CLI"
          active={activeTab === 'mcp'}
          onClick={() => setActiveTab('mcp')}
        />
        <TabButton
          icon={Blocks}
          label="Extensions"
          active={activeTab === 'extensions'}
          onClick={() => setActiveTab('extensions')}
        />
        <TabButton
          icon={Users}
          label="Team"
          active={activeTab === 'team'}
          onClick={() => setActiveTab('team')}
        />
      </ScrollableTabs>

      {/* Appearance Tab */}
      {activeTab === 'appearance' && (
        <>
          {/* Theme Mode & Colors */}
          <section className="bg-card rounded-lg border border-border p-5 space-y-6">
            <div className="flex items-center gap-2">
              <Palette className="w-4 h-4" />
              <h2 className="text-sm font-medium">Theme</h2>
            </div>

            {/* Dark/Light Mode Toggle */}
            <div>
              <label className="text-xs text-muted-foreground block mb-3">Theme Mode</label>
              <div className="flex gap-2 p-1 bg-muted rounded-lg">
                <button
                  onClick={() => setMode('dark')}
                  className={cn(
                    'flex-1 flex items-center justify-center gap-2 px-4 py-2.5 rounded-md text-sm font-medium transition-all',
                    mode === 'dark'
                      ? 'bg-background shadow-sm'
                      : 'text-muted-foreground hover:text-foreground'
                  )}
                >
                  <Moon className="w-4 h-4" />
                  Dark
                </button>
                <button
                  onClick={() => setMode('light')}
                  className={cn(
                    'flex-1 flex items-center justify-center gap-2 px-4 py-2.5 rounded-md text-sm font-medium transition-all',
                    mode === 'light'
                      ? 'bg-background shadow-sm'
                      : 'text-muted-foreground hover:text-foreground'
                  )}
                >
                  <Sun className="w-4 h-4" />
                  Light
                </button>
              </div>
            </div>

            {/* Theme Variants */}
            <div>
              <label className="text-xs text-muted-foreground block mb-3">Theme Style</label>
              <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-5 gap-2">
                {availableVariants.map((v) => {
                  const isSelected = variant === v.value
                  const bgColor = mode === 'dark'
                    ? darkThemeColors[v.value as DarkTheme]?.background
                    : lightThemeColors[v.value as LightTheme]?.background
                  return (
                    <button
                      key={v.value}
                      onClick={() => setVariant(v.value)}
                      className={cn(
                        'flex flex-col items-center gap-1.5 p-3 rounded-lg border-2 transition-all group',
                        isSelected
                          ? 'border-primary bg-primary/5'
                          : 'border-border hover:border-muted-foreground/30'
                      )}
                    >
                      <div
                        className="w-8 h-8 rounded-full ring-2 ring-border"
                        style={{ backgroundColor: bgColor ? `hsl(${bgColor})` : undefined }}
                      />
                      <div className="text-xs font-medium">{v.label}</div>
                      <div className="text-[10px] text-muted-foreground text-center leading-tight">{v.description}</div>
                    </button>
                  )
                })}
              </div>
            </div>

            {/* Accent Colors */}
            <div>
              <label className="text-xs text-muted-foreground block mb-3">Accent Color</label>
              <div className="flex flex-wrap gap-3">
                {accentColors.map((c) => (
                  <button
                    key={c.value}
                    onClick={() => setAccentColor(c.value)}
                    title={c.label}
                    className={cn(
                      'w-9 h-9 rounded-full border-2 transition-all hover:scale-110 relative',
                      accentColor === c.value ? 'border-foreground ring-2 ring-offset-2 ring-offset-background ring-foreground/20' : 'border-transparent'
                    )}
                    style={{ backgroundColor: `hsl(${accentColorMap[c.value]})` }}
                  >
                    {accentColor === c.value && (
                      <Check className="absolute inset-0 m-auto w-4 h-4 text-white drop-shadow-md" />
                    )}
                  </button>
                ))}
              </div>
            </div>
          </section>

          {/* Typography */}
          <section className="bg-card rounded-lg border border-border p-5 space-y-6">
            <div className="flex items-center gap-2">
              <Type className="w-4 h-4" />
              <h2 className="text-sm font-medium">Typography</h2>
            </div>

            {/* App Font Size */}
            <div className="rounded-lg border border-border bg-muted/20 p-4 space-y-3">
              <div className="flex items-start justify-between gap-2">
                <div>
                  <div className="text-xs font-medium text-foreground">App Font Size</div>
                  <div className="text-[11px] text-muted-foreground mt-0.5">Sidebar, tables, panels and all UI text</div>
                </div>
                <span className="text-xs text-primary font-semibold tabular-nums">{fontSize}px</span>
              </div>
              <div className="flex items-center gap-3">
                <span className="text-[11px] text-muted-foreground w-6">10</span>
                <input
                  type="range"
                  min="10"
                  max="20"
                  step="1"
                  value={fontSizeValue}
                  onChange={(e) => handleFontSizeChange(e.target.value)}
                  className="flex-1 h-2 bg-muted rounded-full appearance-none cursor-pointer outline-none"
                  style={{
                    background: `linear-gradient(to right, hsl(${accentColorMap[accentColor]}) 0%, hsl(${accentColorMap[accentColor]}) ${((fontSize - 10) / 10) * 100}%, hsl(var(--border)) ${((fontSize - 10) / 10) * 100}%, hsl(var(--border)) 100%)`,
                  }}
                />
                <span className="text-[11px] text-muted-foreground w-6 text-right">20</span>
              </div>
              <div className="flex justify-between">
                {['10', '12', '14', '16', '18', '20'].map((size) => (
                  <button
                    key={size}
                    onClick={() => handleFontSizeChange(size)}
                    className={cn(
                      'text-[10px] px-1.5 py-0.5 rounded transition-colors',
                      fontSize === parseInt(size, 10)
                        ? 'text-primary font-medium'
                        : 'text-muted-foreground hover:text-foreground'
                    )}
                  >
                    {size}
                  </button>
                ))}
              </div>
            </div>

            {/* Editor Font Size */}
            <div className="rounded-lg border border-border bg-muted/20 p-4 space-y-3">
              <div className="flex items-start justify-between gap-2">
                <div>
                  <div className="text-xs font-medium text-foreground">Editor Font Size</div>
                  <div className="text-[11px] text-muted-foreground mt-0.5">Request / response editors and code panels</div>
                </div>
                <span className="text-xs text-primary font-semibold tabular-nums">{editorFontSize}px</span>
              </div>
              <div className="flex items-center gap-3">
                <span className="text-[11px] text-muted-foreground w-6">10</span>
                <input
                  type="range"
                  min="10"
                  max="20"
                  step="1"
                  value={editorFontSizeValue}
                  onChange={(e) => handleEditorFontSizeChange(e.target.value)}
                  className="flex-1 h-2 bg-muted rounded-full appearance-none cursor-pointer outline-none"
                  style={{
                    background: `linear-gradient(to right, hsl(${accentColorMap[accentColor]}) 0%, hsl(${accentColorMap[accentColor]}) ${((editorFontSize - 10) / 10) * 100}%, hsl(var(--border)) ${((editorFontSize - 10) / 10) * 100}%, hsl(var(--border)) 100%)`,
                  }}
                />
                <span className="text-[11px] text-muted-foreground w-6 text-right">20</span>
              </div>
              <div className="flex justify-between">
                {['10', '12', '14', '16', '18', '20'].map((size) => (
                  <button
                    key={size}
                    onClick={() => handleEditorFontSizeChange(size)}
                    className={cn(
                      'text-[10px] px-1.5 py-0.5 rounded transition-colors',
                      editorFontSize === parseInt(size, 10)
                        ? 'text-primary font-medium'
                        : 'text-muted-foreground hover:text-foreground'
                    )}
                  >
                    {size}
                  </button>
                ))}
              </div>
            </div>

            {/* Font Family */}
            <div>
              <label className="text-xs text-muted-foreground block mb-3">Font Family</label>
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                {fontOptions.map((font) => (
                  <button
                    key={font.value}
                    onClick={() => setFontFamily(font.value)}
                    className={cn(
                      'flex flex-col items-start p-3 rounded-lg border-2 text-left transition-all',
                      fontFamily === font.value
                        ? 'border-primary bg-primary/5'
                        : 'border-border hover:border-muted-foreground/30'
                    )}
                  >
                    <div className="font-medium text-sm" style={{ fontFamily: fontFamilyMap[font.value].stack }}>
                      {font.label}
                    </div>
                    <div className="text-[10px] text-muted-foreground mt-0.5">{font.description}</div>
                  </button>
                ))}
              </div>
            </div>

            {/* Text Preview */}
            <div>
              <label className="text-xs text-muted-foreground block mb-2">Preview</label>
              <div className="bg-muted/50 rounded-lg p-4 border border-border overflow-hidden">
                <pre className="whitespace-pre-wrap break-words leading-relaxed" style={{ fontFamily: fontFamilyMap[fontFamily].stack, fontSize: `${editorFontSize}px` }}>
                  {sampleText}
                </pre>
              </div>
            </div>
          </section>

        </>
      )}

      {activeTab === 'shortcuts' && (
        <section className="space-y-5">
          <div className="relative overflow-hidden rounded-2xl border border-border bg-card p-5 shadow-[0_18px_60px_rgba(0,0,0,0.14)]">
            <div className="absolute inset-0 bg-[radial-gradient(circle_at_top_right,hsl(var(--primary)/0.14),transparent_35%)]" />
            <div className="relative flex flex-col gap-5 lg:flex-row lg:items-center lg:justify-between">
              <div className="max-w-2xl">
                <div className="flex items-center gap-2">
                  <Keyboard className="h-4 w-4 text-primary" />
                  <h2 className="text-sm font-medium">Keyboard Shortcuts</h2>
                </div>
                <p className="mt-2 text-sm leading-6 text-muted-foreground">
                  IDE-style shortcuts for navigation and core workflows. Customize each binding below or disable the system entirely.
                </p>
              </div>

              <div className="flex flex-wrap items-center gap-3">
                <button
                  onClick={() => setShortcutEnabled(!shortcutEnabled)}
                  className={cn(
                    'inline-flex items-center gap-2 rounded-xl border px-4 py-2.5 text-sm font-medium transition-all',
                    shortcutEnabled
                      ? 'border-primary/40 bg-primary/12 text-primary'
                      : 'border-border bg-background text-muted-foreground hover:text-foreground'
                  )}
                >
                  <Keyboard size={15} />
                  {shortcutEnabled ? 'Shortcuts Enabled' : 'Shortcuts Disabled'}
                </button>
                <button
                  onClick={resetShortcutBindings}
                  className="inline-flex items-center gap-2 rounded-xl border border-border bg-background px-4 py-2.5 text-sm font-medium text-foreground transition-colors hover:bg-muted"
                >
                  <RotateCcw size={15} />
                  Reset Defaults
                </button>
              </div>
            </div>
          </div>

          {(['Navigation', 'Common', 'Intercept', 'Replay'] as const).map((group) => {
            const items = shortcutDefinitions.filter((definition) => definition.group === group)
            return (
              <section key={group} className="rounded-2xl border border-border bg-card p-5">
                <div className="mb-4 flex items-center justify-between">
                  <div>
                    <h3 className="text-sm font-medium text-foreground">{group}</h3>
                    <p className="mt-1 text-xs text-muted-foreground">
                      {group === 'Navigation' && 'Fast movement between core views.'}
                      {group === 'Common' && 'Context-aware actions shared across request views.'}
                      {group === 'Intercept' && 'Safe combined-key actions for the intercept workflow.'}
                      {group === 'Replay' && 'Keyboard actions for replay execution.'}
                    </p>
                  </div>
                  <div className="rounded-full border border-border bg-background px-3 py-1 text-[11px] font-semibold uppercase tracking-[0.16em] text-muted-foreground">
                    {items.length} actions
                  </div>
                </div>

                <div className="space-y-3">
                  {items.map((definition) => (
                    <ShortcutRow
                      key={definition.id}
                      actionId={definition.id}
                      label={definition.label}
                      description={definition.description}
                      binding={shortcutBindings[definition.id]}
                      onChange={setShortcutBinding}
                    />
                  ))}
                </div>
              </section>
            )
          })}
        </section>
      )}

      {/* Certificate Tab */}
      {activeTab === 'certificate' && (
        <section className="bg-card rounded-lg border border-border p-5 space-y-4">
          <div className="flex items-center gap-2">
            <Shield className="w-4 h-4" />
            <h2 className="text-sm font-medium">CA Certificate</h2>
          </div>
          <p className="text-sm text-muted-foreground">
            Install PandoraBox CA certificate in your browser to intercept HTTPS traffic.
          </p>

          <div className="flex gap-2">
            <a
              href={api.ca.certUrl()}
              download="pandorabox-ca.crt"
              className="inline-flex items-center gap-2 text-sm px-4 py-2 rounded-md bg-primary/20 text-primary hover:bg-primary/30 transition-colors"
            >
              <Download size={14} />
              Download CA Certificate
            </a>
          </div>

          <div className="space-y-2 text-sm">
            <div className="font-medium text-muted-foreground text-xs uppercase tracking-wide">Browser Installation</div>
            <InstallStep
              title="macOS (Chrome / Edge / Safari)"
              steps={[
                'Download the .crt file above',
                'Double-click it → it opens Keychain Access',
                'IMPORTANT: Change destination to "System" keychain (not "login")',
                'Enter your password',
                'Find "PandoraBox CA" in System keychain → double-click',
                'Expand "Trust" → "When using this certificate: Always Trust"',
                'Restart browser completely',
              ]}
            />
            <InstallStep
              title="Firefox (all platforms)"
              steps={[
                'Settings → Privacy & Security → Certificates → View Certificates',
                'Authorities tab → Import → select pandorabox-ca.crt',
                'Check "Trust this CA to identify websites"',
              ]}
            />
            <InstallStep
              title="Windows (Chrome / Edge)"
              steps={[
                'Double-click pandorabox-ca.crt → Install Certificate',
                'Select "Local Machine" → Next',
                'Place in "Trusted Root Certification Authorities"',
                'Restart browser',
              ]}
            />
            <InstallStep
              title="Linux (Chrome)"
              steps={[
                'chrome://settings/certificates → Authorities → Import',
                'Select pandorabox-ca.crt',
                'Check "Trust this certificate for identifying websites"',
              ]}
            />
          </div>
        </section>
      )}

      {/* Proxy Tab */}
      {activeTab === 'proxy' && (
        <section className="bg-card rounded-lg border border-border p-5 space-y-4">
          <div className="flex items-center gap-2">
            <Server className="w-4 h-4" />
            <h2 className="text-sm font-medium">Proxy Configuration</h2>
          </div>

          <div className="space-y-4">
            <div className="bg-muted/50 rounded-lg p-4 border border-border space-y-3">
              <div className="flex items-center gap-2">
                <Globe className="w-4 h-4 text-primary" />
                <div className="text-sm font-medium">HTTP/HTTPS Proxy</div>
              </div>
              <p className="text-sm text-muted-foreground">
                Configure your browser or system to use this proxy. Changes take effect immediately.
              </p>
              <div className="space-y-1">
                <label className="text-xs text-muted-foreground">Proxy Port</label>
                <div className="flex items-center gap-2">
                  <span className="text-sm text-muted-foreground font-mono">127.0.0.1:</span>
                  <input
                    type="number"
                    min={1}
                    max={65535}
                    value={proxyPort}
                    onChange={(e) => setProxyPort(e.target.value)}
                    className="w-24 bg-background border border-border rounded-md px-3 py-1.5 text-sm font-mono text-foreground focus:outline-none focus:ring-1 focus:ring-primary"
                  />
                  <button
                    onClick={() => copyText(`127.0.0.1:${proxyPort}`, 'Copied proxy address')}
                    className="text-xs text-muted-foreground hover:text-foreground"
                    title="Copy to clipboard"
                  >
                    Copy
                  </button>
                </div>
                {proxyPortMsg?.ok && <p className="text-xs text-green-400">{proxyPortMsg.ok}</p>}
                {proxyPortMsg?.err && <p className="text-xs text-red-400">{proxyPortMsg.err}</p>}
              </div>
              <div className="flex justify-end">
                <button
                  onClick={saveProxyPort}
                  disabled={proxyPortSaving || !project}
                  className={cn(
                    'inline-flex items-center gap-2 rounded-xl border px-4 py-2 text-sm font-medium transition-all',
                    proxyPortSaving
                      ? 'opacity-50 cursor-not-allowed border-border text-muted-foreground'
                      : 'border-primary/40 bg-primary/12 text-primary hover:bg-primary/20'
                  )}
                >
                  {proxyPortSaving ? 'Saving…' : 'Save'}
                </button>
              </div>
            </div>


            <div className="bg-muted/50 rounded-lg p-4 border border-border">
              <div className="flex items-center justify-between gap-4">
                <div>
                  <div className="text-sm font-medium">Replay Editor</div>
                  <p className="mt-1 text-sm text-muted-foreground">
                    Automatically update the `Content-Length` header when sending a modified raw replay packet.
                  </p>
                </div>
                <button
                  onClick={() => setAutoContentLength(!autoContentLength)}
                  className={cn(
                    'inline-flex items-center gap-2 rounded-xl border px-4 py-2.5 text-sm font-medium transition-all',
                    autoContentLength
                      ? 'border-primary/40 bg-primary/12 text-primary'
                      : 'border-border bg-background text-muted-foreground hover:text-foreground'
                  )}
                >
                  {autoContentLength ? 'Auto Content-Length On' : 'Auto Content-Length Off'}
                </button>
              </div>
            </div>

            <div className="bg-muted/50 rounded-lg p-4 border border-border space-y-3">
              <div className="flex items-center gap-2">
                <Globe className="w-4 h-4 text-primary" />
                <div className="text-sm font-medium">Upstream Proxy</div>
              </div>
              <p className="text-xs text-muted-foreground">
                Route all outbound traffic through another proxy.
                Supported: <code className="font-mono">http://</code>, <code className="font-mono">socks5://</code>.
                Leave empty to connect directly.
              </p>
              <div className="space-y-1">
                <label className="text-xs text-muted-foreground">Proxy URL</label>
                <input
                  type="text"
                  value={upstreamURL}
                  onChange={(e) => setUpstreamURL(e.target.value)}
                  placeholder="http://127.0.0.1:8080  or  socks5://user:pass@host:1080"
                  className="w-full bg-background border border-border rounded-md px-3 py-2 text-sm font-mono text-foreground placeholder:text-muted-foreground/40 focus:outline-none focus:ring-1 focus:ring-primary"
                />
                {upstreamError && <p className="text-xs text-red-400">{upstreamError}</p>}
              </div>
              <div className="flex items-center justify-between">
                <p className="text-xs text-muted-foreground">
                  {upstreamURL.trim() ? 'Traffic routes through the proxy above.' : 'Direct connections (no upstream proxy).'}
                </p>
                <button
                  onClick={saveUpstreamProxy}
                  disabled={upstreamSaving || !project}
                  className={cn(
                    'inline-flex items-center gap-2 rounded-xl border px-4 py-2 text-sm font-medium transition-all',
                    upstreamSaving
                      ? 'opacity-50 cursor-not-allowed border-border text-muted-foreground'
                      : 'border-primary/40 bg-primary/12 text-primary hover:bg-primary/20'
                  )}
                >
                  {upstreamSaving ? 'Saving…' : 'Save'}
                </button>
              </div>
            </div>
          </div>
        </section>
      )}

      {/* Agent CLI Tab */}
      {activeTab === 'mcp' && (
        <section className="bg-card rounded-lg border border-border p-5 space-y-4">
          <div className="flex items-center gap-2">
            <Bot className="w-4 h-4" />
            <h2 className="text-sm font-medium">Agent CLI</h2>
          </div>

          <div className="space-y-4">
            {window.electron && (
              <div className="bg-muted/50 rounded-lg p-4 border border-border">
                <div className="flex items-center justify-between gap-4">
                  <div>
                    <div className="text-sm font-medium">Terminal Command</div>
                    <p className="mt-1 text-sm text-muted-foreground">
                      The installer only bundles <code className="font-mono">pandorabox</code> inside the app — it
                      isn't on your shell's PATH until you install it.
                      {cliStatus?.installed && (
                        <> Installed at <code className="font-mono">{cliStatus.path}</code>.</>
                      )}
                    </p>
                  </div>
                  <button
                    disabled={cliInstalling}
                    onClick={installCli}
                    className={cn(
                      'inline-flex shrink-0 items-center gap-2 rounded-xl border px-4 py-2.5 text-sm font-medium transition-all',
                      cliInstalling && 'opacity-50 cursor-not-allowed',
                      cliStatus?.installed
                        ? 'border-primary/40 bg-primary/12 text-primary'
                        : 'border-border bg-background text-muted-foreground hover:text-foreground'
                    )}
                  >
                    {cliInstalling ? 'Installing…' : cliStatus?.installed ? 'Reinstall Command' : 'Install Command'}
                  </button>
                </div>
                {cliManualCommand && (
                  <div className="mt-3 space-y-1.5">
                    <p className="text-xs text-muted-foreground">Run this manually instead:</p>
                    <div className="relative">
                      <pre className="overflow-x-auto rounded-md border border-border bg-background px-3 py-2 text-xs font-mono text-foreground whitespace-pre-wrap break-all">
                        {cliManualCommand}
                      </pre>
                      <button
                        onClick={() => copyText(cliManualCommand, 'Copied command')}
                        className="absolute top-2 right-2 text-xs text-muted-foreground hover:text-foreground"
                        title="Copy to clipboard"
                      >
                        Copy
                      </button>
                    </div>
                  </div>
                )}
              </div>
            )}

            <div className="bg-muted/50 rounded-lg p-4 border border-border space-y-4">
              <div>
                <div className="text-sm font-medium">Agent Skill</div>
                <p className="mt-1 text-xs text-muted-foreground">
                  Paste this into Codex, Claude Code, or another coding agent so it installs the PandoraBox CLI skill for itself.
                </p>
              </div>

              <div className="relative">
                <pre className="overflow-x-auto rounded-md border border-border bg-card px-3 py-2 text-xs font-mono text-foreground whitespace-pre-wrap">
                  {SKILL_INSTALL_PROMPT}
                </pre>
                <button
                  onClick={() => copyText(SKILL_INSTALL_PROMPT, 'Copied install prompt')}
                  className="absolute top-2 right-2 text-xs text-muted-foreground hover:text-foreground"
                  title="Copy to clipboard"
                >
                  Copy
                </button>
              </div>

              <div className="rounded-xl border border-border bg-background/50 px-3 py-2 text-xs text-muted-foreground">
                Installs from <code className="font-mono">skills/pandorabox-cli/SKILL.md</code> in the repo. The skill tells agents to list first, fetch only the needed request, and request bodies only with explicit byte limits.
              </div>
            </div>

            <div className="bg-muted/50 rounded-lg p-4 border border-border space-y-2">
              <div className="text-sm font-medium">Compact CLI Commands</div>
              <p className="text-xs text-muted-foreground">
                Commands print bounded summaries by default. Add <code className="font-mono">--json</code> only when structured output is needed.
              </p>
              <div className="relative">
                <pre className="bg-background rounded-md border border-border p-3 text-xs font-mono text-foreground overflow-x-auto leading-relaxed">
{`pandorabox status
pandorabox traffic list -n 20
pandorabox traffic get 47 --headers
pandorabox traffic get 47 --body response --max-bytes 2000
pandorabox replay send 47
pandorabox intercept queue`}
                </pre>
                <button
                  onClick={() => copyText('pandorabox status\npandorabox traffic list -n 20\npandorabox traffic get 47 --headers\npandorabox traffic get 47 --body response --max-bytes 2000\npandorabox replay send 47\npandorabox intercept queue', 'Copied CLI commands')}
                  className="absolute top-2 right-2 text-xs text-muted-foreground hover:text-foreground"
                  title="Copy to clipboard"
                >
                  Copy
                </button>
              </div>
            </div>

            <div className="bg-muted/50 rounded-lg p-4 border border-border">
              <div className="flex items-center justify-between gap-4">
                <div>
                  <div className="text-sm font-medium">Legacy MCP Access</div>
                  <p className="mt-1 text-sm text-muted-foreground">
                    MCP is no longer the default agent interface. It only runs when the backend starts with <code className="font-mono">--enable-mcp</code>.
                  </p>
                </div>
                <button
                  disabled={mcpTogglePending || !project}
                  onClick={async () => {
                    if (!project) return
                    const next = !project.mcp_disabled
                    setMcpTogglePending(true)
                    try {
                      const updated = await api.project.update({ mcp_disabled: next })
                      setProject(updated)
                    } finally {
                      setMcpTogglePending(false)
                    }
                  }}
                  className={cn(
                    'inline-flex items-center gap-2 rounded-xl border px-4 py-2.5 text-sm font-medium transition-all',
                    mcpTogglePending && 'opacity-50 cursor-not-allowed',
                    !project?.mcp_disabled
                      ? 'border-primary/40 bg-primary/12 text-primary'
                      : 'border-border bg-background text-muted-foreground hover:text-foreground'
                  )}
                >
                  {mcpTogglePending ? 'Saving...' : !project?.mcp_disabled ? 'Legacy MCP Allowed' : 'Legacy MCP Blocked'}
                </button>
              </div>
            </div>

            <div className="bg-muted/50 rounded-lg p-4 border border-border space-y-4">
              <div className="flex items-center justify-between gap-4">
                <div className="space-y-1">
                  <div className="flex items-center gap-2">
                    <LayoutDashboard className="w-4 h-4 text-primary" />
                    <div className="text-sm font-medium">Legacy MCP Status</div>
                  </div>
                  <p className="text-sm text-muted-foreground">
                    Use this only for older MCP workflows. New agent workflows should call the local CLI.
                  </p>
                </div>
                <div className={cn('rounded-full border px-3 py-1 text-xs font-medium', mcpHealthTone)}>
                  {mcpHealthLabel}
                </div>
              </div>

              <div className="grid gap-3 md:grid-cols-3">
                <div className="rounded-xl border border-border bg-background/70 p-3">
                  <div className="text-[11px] uppercase tracking-[0.2em] text-muted-foreground">Transport</div>
                  <div className="mt-2 text-sm font-medium text-foreground">
                    {mcpStatus?.transport || 'streamable-http+legacy-sse'}
                  </div>
                </div>
                <div className="rounded-xl border border-border bg-background/70 p-3">
                  <div className="text-[11px] uppercase tracking-[0.2em] text-muted-foreground">Port</div>
                  <div className="mt-2 font-mono text-sm text-foreground">{mcpStatus?.port || mcpPort}</div>
                </div>
                <div className="rounded-xl border border-border bg-background/70 p-3">
                  <div className="text-[11px] uppercase tracking-[0.2em] text-muted-foreground">Access</div>
                  <div className="mt-2 text-sm text-foreground">
                    {mcpStatus?.access_enabled ? 'Allowed for this project' : 'Blocked by project setting'}
                  </div>
                </div>
              </div>

              {mcpStatus?.last_error && (
                <div className="rounded-xl border border-red-500/30 bg-red-500/10 px-3 py-2 text-sm text-red-200">
                  {mcpStatus.last_error}
                </div>
              )}

              <div className="space-y-2">
                <div className="text-xs uppercase tracking-[0.2em] text-muted-foreground">Legacy MCP Endpoint</div>
                <div className="flex items-center gap-2">
                  <code className="flex-1 overflow-x-auto font-mono text-primary bg-background px-3 py-2 rounded-md text-sm">
                    {mcpEndpoint}
                  </code>
                  <button
                    onClick={() => copyText(mcpEndpoint, 'Copied MCP endpoint')}
                    className="text-xs text-muted-foreground hover:text-foreground"
                    title="Copy to clipboard"
                  >
                    Copy
                  </button>
                </div>
                <p className="text-xs text-muted-foreground">
                  Start PandoraBox with <code className="font-mono">pandorabox serve --enable-mcp</code> to expose this endpoint. SSE compatibility remains at <code className="font-mono">{legacySSEEndpoint}</code>.
                </p>
              </div>

              <div className="space-y-1">
                <label className="text-xs text-muted-foreground">Legacy MCP Port</label>
                <input
                  type="number"
                  min={1}
                  max={65535}
                  value={mcpPort}
                  onChange={(e) => setMcpPort(e.target.value)}
                  className="w-24 bg-background border border-border rounded-md px-3 py-1.5 text-sm font-mono text-foreground focus:outline-none focus:ring-1 focus:ring-primary"
                />
                {mcpPortMsg?.ok && <p className="text-xs text-green-400">{mcpPortMsg.ok}</p>}
                {mcpPortMsg?.err && <p className="text-xs text-red-400">{mcpPortMsg.err}</p>}
              </div>
              <div className="flex justify-end">
                <button
                  onClick={saveMcpPort}
                  disabled={mcpPortSaving || !project}
                  className={cn(
                    'inline-flex items-center gap-2 rounded-xl border px-4 py-2 text-sm font-medium transition-all',
                    mcpPortSaving
                      ? 'opacity-50 cursor-not-allowed border-border text-muted-foreground'
                      : 'border-primary/40 bg-primary/12 text-primary hover:bg-primary/20'
                  )}
                >
                  {mcpPortSaving ? 'Saving…' : 'Save'}
                </button>
              </div>
            </div>
          </div>
        </section>
      )}

      {/* Extensions Tab */}
      {activeTab === 'extensions' && <ExtensionsSettings />}

      {/* Team Tab */}
      {activeTab === 'team' && <TeamSettings />}
    </div>
  )
}

function ExtensionsSettings() {
  const [extensions, setExtensions] = useState<Extension[] | null>(null)
  const [pending, setPending] = useState<string | null>(null)

  const load = () => api.extensions.list().then((r) => setExtensions(r.extensions)).catch(() => setExtensions([]))
  useEffect(() => { load() }, [])

  async function toggle(ext: Extension) {
    setPending(ext.id)
    try {
      await api.extensions.toggle(ext.id, !ext.enabled)
      setExtensions((prev) => prev?.map((e) => (e.id === ext.id ? { ...e, enabled: !e.enabled } : e)) ?? null)
      toast.success(`${ext.name} ${ext.enabled ? 'disabled' : 'enabled'}`)
    } catch {
      toast.error('Could not update extension')
    } finally {
      setPending(null)
    }
  }

  async function reload() {
    try {
      const r = await api.extensions.reload()
      setExtensions(r.extensions)
      toast.success('Extensions reloaded')
    } catch {
      toast.error('Reload failed')
    }
  }

  return (
    <section className="bg-card rounded-lg border border-border p-5 space-y-4">
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-2">
          <Blocks className="w-4 h-4" />
          <h2 className="text-sm font-medium">Extensions</h2>
        </div>
        <button
          onClick={reload}
          className="text-xs text-muted-foreground hover:text-foreground inline-flex items-center gap-1.5"
          title="Rescan the project's extensions folder"
        >
          <RotateCcw size={12} /> Reload
        </button>
      </div>
      <p className="text-sm text-muted-foreground">
        Sandboxed WASM plugins, shared across all projects, from <code className="font-mono">~/.pandorabox/extensions/</code>.
        Each runs in an isolated runtime with no filesystem, network, or environment access unless its manifest requests
        it, and can inspect, modify, or drop requests and responses.
      </p>

      {extensions === null ? (
        <div className="text-sm text-muted-foreground">Loading…</div>
      ) : extensions.length === 0 ? (
        <div className="rounded-xl border border-border bg-background/50 px-4 py-6 text-center text-sm text-muted-foreground">
          No extensions found. Drop a folder with a <code className="font-mono">pandorabox-ext.json</code> and a
          <code className="font-mono"> .wasm</code> into <code className="font-mono">~/.pandorabox/extensions/</code>, then Reload.
        </div>
      ) : (
        <div className="space-y-2">
          {extensions.map((ext) => (
            <div key={ext.id} className="flex items-start justify-between gap-4 rounded-xl border border-border bg-background/50 p-4">
              <div className="min-w-0 space-y-1">
                <div className="flex items-center gap-2">
                  <span className="text-sm font-medium text-foreground truncate">{ext.name}</span>
                  <span className="text-[11px] font-mono text-muted-foreground">v{ext.version}</span>
                </div>
                {ext.description && <p className="text-xs text-muted-foreground">{ext.description}</p>}
                <div className="flex flex-wrap gap-1.5 pt-1">
                  {ext.hooks.map((h) => (
                    <span key={h} className="rounded-full border border-border bg-background px-2 py-0.5 text-[10px] font-mono text-muted-foreground">{h}</span>
                  ))}
                  {(ext.permissions ?? []).map((p) => (
                    <span key={p} className="rounded-full border border-primary/30 bg-primary/10 px-2 py-0.5 text-[10px] font-mono text-primary">{p}</span>
                  ))}
                </div>
              </div>
              <button
                onClick={() => toggle(ext)}
                disabled={pending === ext.id}
                className={cn(
                  'shrink-0 inline-flex items-center gap-2 rounded-xl border px-4 py-2 text-sm font-medium transition-all',
                  pending === ext.id
                    ? 'opacity-50 cursor-not-allowed border-border text-muted-foreground'
                    : ext.enabled
                      ? 'border-primary/40 bg-primary/12 text-primary hover:bg-primary/20'
                      : 'border-border text-muted-foreground hover:bg-muted hover:text-foreground'
                )}
              >
                {ext.enabled ? 'Enabled' : 'Disabled'}
              </button>
            </div>
          ))}
        </div>
      )}
    </section>
  )
}

// Single-row tab strip that scrolls horizontally with chevron arrows when the
// tabs don't all fit (instead of overflowing the page). The arrows appear only
// on the side there is more to see, and the active tab is scrolled into view.
function ScrollableTabs({ children, activeKey }: { children: React.ReactNode; activeKey: string }) {
  const ref = useRef<HTMLDivElement>(null)
  const [canLeft, setCanLeft] = useState(false)
  const [canRight, setCanRight] = useState(false)

  const update = () => {
    const el = ref.current
    if (!el) return
    setCanLeft(el.scrollLeft > 1)
    setCanRight(el.scrollLeft + el.clientWidth < el.scrollWidth - 1)
  }

  useEffect(() => {
    update()
    const el = ref.current
    if (!el) return
    const ro = new ResizeObserver(update)
    ro.observe(el)
    window.addEventListener('resize', update)
    return () => {
      ro.disconnect()
      window.removeEventListener('resize', update)
    }
  }, [])

  // Keep the selected tab visible when it changes (e.g. clicked while partly off-screen).
  useEffect(() => {
    const el = ref.current
    if (!el) return
    const activeBtn = el.querySelector<HTMLElement>('[data-active="true"]')
    activeBtn?.scrollIntoView({ inline: 'nearest', block: 'nearest' })
    update()
  }, [activeKey])

  const scroll = (dir: number) => {
    const el = ref.current
    if (!el) return
    el.scrollBy({ left: dir * Math.max(160, el.clientWidth * 0.6), behavior: 'smooth' })
  }

  return (
    <div className="relative mb-6">
      {canLeft && (
        <button
          type="button"
          aria-label="Scroll tabs left"
          onClick={() => scroll(-1)}
          className="absolute inset-y-0 left-0 z-10 flex items-center rounded-l-lg bg-gradient-to-r from-muted via-muted to-transparent pl-1 pr-4 text-muted-foreground hover:text-foreground"
        >
          <ChevronLeft size={16} />
        </button>
      )}
      <div
        ref={ref}
        onScroll={update}
        className="flex gap-2 p-1 bg-muted rounded-lg overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
      >
        {children}
      </div>
      {canRight && (
        <button
          type="button"
          aria-label="Scroll tabs right"
          onClick={() => scroll(1)}
          className="absolute inset-y-0 right-0 z-10 flex items-center rounded-r-lg bg-gradient-to-l from-muted via-muted to-transparent pr-1 pl-4 text-muted-foreground hover:text-foreground"
        >
          <ChevronRight size={16} />
        </button>
      )}
    </div>
  )
}

function TabButton({ icon: Icon, label, active, onClick }: { icon: any; label: string; active: boolean; onClick: () => void }) {
  return (
    <button
      onClick={onClick}
      data-active={active}
      className={cn(
        'flex shrink-0 items-center gap-2 px-4 py-2 rounded-md text-sm font-medium transition-all whitespace-nowrap',
        active
          ? 'bg-background shadow-sm text-foreground'
          : 'text-muted-foreground hover:text-foreground'
      )}
    >
      <Icon size={16} />
      {label}
    </button>
  )
}

function ShortcutRow({
  actionId,
  label,
  description,
  binding,
  onChange,
}: {
  actionId: ShortcutActionId
  label: string
  description: string
  binding: string
  onChange: (actionId: ShortcutActionId, binding: string) => void
}) {
  const [capturing, setCapturing] = useState(false)

  function handleKeyDown(event: React.KeyboardEvent<HTMLButtonElement>) {
    if (!capturing) return

    event.preventDefault()
    event.stopPropagation()

    if (event.key === 'Escape') {
      setCapturing(false)
      return
    }

    if (event.key === 'Backspace' || event.key === 'Delete') {
      onChange(actionId, '')
      setCapturing(false)
      return
    }

    const shortcut = eventToShortcut(event.nativeEvent)
    if (!shortcut) return

    onChange(actionId, shortcut)
    setCapturing(false)
  }

  return (
    <div className="flex flex-col gap-3 rounded-xl border border-border/80 bg-muted/25 px-4 py-3 lg:flex-row lg:items-center lg:justify-between">
      <div className="min-w-0">
        <div className="text-sm font-medium text-foreground">{label}</div>
        <div className="mt-1 text-xs text-muted-foreground">{description}</div>
      </div>

      <div className="flex items-center gap-2">
        <button
          type="button"
          data-shortcut-capture="true"
          onClick={() => setCapturing((value) => !value)}
          onKeyDown={handleKeyDown}
          className={cn(
            'min-w-40 rounded-xl border px-3 py-2 text-left font-mono text-xs transition-all',
            capturing
              ? 'border-primary bg-primary/12 text-primary shadow-[0_0_0_1px_hsl(var(--primary)/0.08)]'
              : 'border-border bg-background text-foreground hover:bg-muted'
          )}
        >
          {capturing ? 'Press keys...' : binding ? formatShortcut(binding) : 'Unassigned'}
        </button>
        {binding && (
          <button
            type="button"
            onClick={() => onChange(actionId, '')}
            className="rounded-lg border border-border px-3 py-2 text-xs font-medium text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
          >
            Clear
          </button>
        )}
      </div>
    </div>
  )
}

function InstallStep({ title, steps }: { title: string; steps: string[] }) {
  return (
    <details className="group">
      <summary className="cursor-pointer text-sm text-foreground/80 hover:text-foreground py-1 select-none">
        {title}
      </summary>
      <ol className="mt-1 ml-4 space-y-1">
        {steps.map((s, i) => (
          <li key={i} className="text-xs text-muted-foreground list-decimal list-inside">{s}</li>
        ))}
      </ol>
    </details>
  )
}
