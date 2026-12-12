const { app, BrowserWindow, Tray, Menu, nativeImage, shell, ipcMain, dialog } = require('electron')
const { spawn, spawnSync, execFile } = require('child_process')
const { promisify } = require('util')
const path = require('path')
const http = require('http')
const fs = require('fs')
const os = require('os')
const zlib = require('zlib')

const execFileAsync = promisify(execFile)

let mainWindow = null
let launcherWindow = null
let tray = null
let backendProcess = null

function getAppIconPath(preferredExt = process.platform === 'win32' ? 'ico' : 'png') {
  const buildDir = path.join(__dirname, '..', 'build')
  const candidates = [
    path.join(buildDir, `icon.${preferredExt}`),
    path.join(buildDir, 'icon.png'),
    path.join(buildDir, 'icon.ico'),
  ]
  return candidates.find((candidate) => {
    try { return fs.existsSync(candidate) } catch { return false }
  }) || null
}

function getAppIcon(preferredExt) {
  const iconPath = getAppIconPath(preferredExt)
  if (!iconPath) return undefined
  const icon = nativeImage.createFromPath(iconPath)
  return icon.isEmpty() ? undefined : icon
}

function windowOptionsWithIcon(options) {
  const icon = getAppIcon()
  return icon ? { ...options, icon } : options
}

function configureAppIdentity() {
  app.setName('PandoraBox')
  if (process.platform === 'win32') {
    app.setAppUserModelId('com.pandorabox.app')
  }
  if (process.platform === 'darwin' && app.dock) {
    const dockIcon = getAppIcon('png')
    if (dockIcon) app.dock.setIcon(dockIcon)
  }
}

// Find the Go binary - in packaged app it's in resources/, in dev it's in ../bin/
function getBackendPath() {
  const binaryName = process.platform === 'win32' ? 'pandorabox.exe' : 'pandorabox'
  if (app.isPackaged) {
    return path.join(process.resourcesPath, binaryName)
  }
  // In dev: repo root bin/pandorabox
  return path.join(__dirname, '../../bin/pandorabox')
}

// Installers only place the binary inside the app bundle, which is never on
// the user's shell PATH. This symlinks (mac/linux) or PATH-registers
// (Windows) it so `pandorabox status` etc. work from any terminal.
const CLI_LINK_PATH = '/usr/local/bin/pandorabox'

function shSingleQuote(value) {
  return `'${String(value).replace(/'/g, `'\\''`)}'`
}

function appleScriptEscape(value) {
  return String(value).replace(/\\/g, '\\\\').replace(/"/g, '\\"')
}

function symlinkUnprivileged(binaryPath) {
  try {
    fs.mkdirSync('/usr/local/bin', { recursive: true })
    try { fs.unlinkSync(CLI_LINK_PATH) } catch {}
    fs.symlinkSync(binaryPath, CLI_LINK_PATH)
    return true
  } catch {
    return false
  }
}

async function symlinkPrivileged(binaryPath) {
  const innerCmd = `mkdir -p /usr/local/bin && ln -sf ${shSingleQuote(binaryPath)} ${shSingleQuote(CLI_LINK_PATH)}`
  if (process.platform === 'darwin') {
    const script = `do shell script "${appleScriptEscape(innerCmd)}" with administrator privileges`
    await execFileAsync('osascript', ['-e', script])
    return
  }
  // Linux: PolicyKit graphical prompt. Throws (ENOENT) if unavailable.
  await execFileAsync('pkexec', ['sh', '-c', innerCmd])
}

async function getWindowsUserPath() {
  const { stdout } = await execFileAsync('powershell', [
    '-NoProfile', '-Command', "[Environment]::GetEnvironmentVariable('Path','User')",
  ])
  return stdout.trim()
}

async function getCliStatus() {
  const binaryPath = getBackendPath()
  if (process.platform === 'win32') {
    const resourcesDir = path.dirname(binaryPath)
    try {
      const entries = (await getWindowsUserPath()).split(';').map((p) => p.trim()).filter(Boolean)
      const installed = entries.some((p) => path.resolve(p).toLowerCase() === path.resolve(resourcesDir).toLowerCase())
      return { installed, path: resourcesDir }
    } catch {
      return { installed: false, path: resourcesDir }
    }
  }
  try {
    const installed = fs.realpathSync(CLI_LINK_PATH) === fs.realpathSync(binaryPath)
    return { installed, path: CLI_LINK_PATH }
  } catch {
    return { installed: false, path: CLI_LINK_PATH }
  }
}

async function installCli() {
  const binaryPath = getBackendPath()
  if (!fs.existsSync(binaryPath)) {
    return { ok: false, error: 'CLI binary not found in this install.' }
  }

  if (process.platform === 'win32') {
    const resourcesDir = path.dirname(binaryPath)
    try {
      const entries = (await getWindowsUserPath()).split(';').map((p) => p.trim()).filter(Boolean)
      const already = entries.some((p) => path.resolve(p).toLowerCase() === path.resolve(resourcesDir).toLowerCase())
      if (!already) {
        const nextPath = entries.concat(resourcesDir).join(';').replace(/'/g, "''")
        await execFileAsync('powershell', [
          '-NoProfile', '-Command', `[Environment]::SetEnvironmentVariable('Path', '${nextPath}', 'User')`,
        ])
      }
      return { ok: true, path: resourcesDir, restartShell: true }
    } catch (err) {
      return { ok: false, error: err.message || String(err) }
    }
  }

  if (symlinkUnprivileged(binaryPath)) {
    return { ok: true, path: CLI_LINK_PATH }
  }

  try {
    await symlinkPrivileged(binaryPath)
    return { ok: true, path: CLI_LINK_PATH }
  } catch {
    return {
      ok: false,
      error: 'Could not install automatically.',
      manualCommand: `sudo mkdir -p /usr/local/bin && sudo ln -sf "${binaryPath}" ${CLI_LINK_PATH}`,
    }
  }
}

// Make the bundled Go sidecar runnable after a real download + install.
// Without this the app installs but reports "backend not up":
//   - macOS: a downloaded app's nested binary carries the com.apple.quarantine
//     flag; Gatekeeper SIGKILLs it on exec (even though it's ad-hoc signed), so
//     the backend never starts. The main app already passed Gatekeeper, so it
//     can strip the flag from the sidecar, after which the binary runs.
//   - Unix: ensure the executable bit (some packaging drops it).
function prepareBackendBinary(binaryPath) {
  if (process.platform === 'win32') return
  try { fs.chmodSync(binaryPath, 0o755) } catch {}
  if (process.platform === 'darwin') {
    // Remove quarantine from the sidecar (and anything beside it). Ignore errors
    // (e.g. attribute absent, or a read-only mount — nothing to strip there).
    try { spawnSync('xattr', ['-dr', 'com.apple.quarantine', binaryPath], { timeout: 5000 }) } catch {}
  }
}

function startBackend({ projectPath, proxyPort, mcpPort } = {}) {
  const binaryPath = getBackendPath()

  // Check if binary exists
  if (!fs.existsSync(binaryPath)) {
    console.error('Backend binary not found at:', binaryPath)
    return
  }

  prepareBackendBinary(binaryPath)

  const args = ['serve']
  if (projectPath) args.push('--project', projectPath)
  if (proxyPort)   args.push('--proxy-port', String(proxyPort))
  if (mcpPort)     args.push('--mcp-port',   String(mcpPort))
  if (process.env.PANDORABOX_VERBOSE) args.push('--verbose')

  backendProcess = spawn(binaryPath, args, {
    stdio: ['ignore', 'pipe', 'pipe'],
  })

  // Surface spawn failures (EACCES, killed by Gatekeeper, etc.) instead of
  // silently timing out in waitForBackend.
  backendProcess.on('error', (err) => {
    console.error('[backend] failed to start:', err && err.message ? err.message : err)
  })
  backendProcess.stdout.on('data', (data) => {
    console.log('[backend]', data.toString().trim())
  })
  backendProcess.stderr.on('data', (data) => {
    console.error('[backend]', data.toString().trim())
  })
  backendProcess.on('exit', (code, signal) => {
    console.log('[backend] exited with code', code, signal ? `(signal ${signal})` : '')
  })
}

function createLauncher() {
  // Load the built React app from disk (backend not started yet)
  const distIndex = path.join(__dirname, '..', 'dist', 'index.html')

  launcherWindow = new BrowserWindow(windowOptionsWithIcon({
    width: 560,
    height: 480,
    resizable: false,
    frame: false,
    backgroundColor: '#111318',
    webPreferences: {
      contextIsolation: true,
      nodeIntegration: false,
      preload: path.join(__dirname, 'launcher-preload.cjs'),
    },
    show: false,
  }))
  launcherWindow.loadFile(distIndex, { query: { launcher: '1' } })
  launcherWindow.once('ready-to-show', () => launcherWindow.show())
  launcherWindow.on('closed', () => {
    launcherWindow = null
    // Dismissing the launcher before a project is launched leaves no tray and
    // no main window, so quit the whole app. During a real launch the backend
    // is already spawned (and the main window is being created), so this guard
    // is skipped.
    if (!mainWindow && !backendProcess) app.quit()
  })
}

function waitForBackend(retries = 30) {
  return new Promise((resolve, reject) => {
    function check(n) {
      const req = http.get('http://localhost:7777/api/proxy/status', (res) => {
        resolve()
      })
      req.on('error', () => {
        if (n <= 0) {
          reject(new Error('Backend did not start in time'))
          return
        }
        setTimeout(() => check(n - 1), 500)
      })
      req.end()
    }
    check(retries)
  })
}

function createWindow() {
  mainWindow = new BrowserWindow(windowOptionsWithIcon({
    width: 1400,
    height: 900,
    minWidth: 900,
    minHeight: 600,
    backgroundColor: '#111318',
    // 'default' gives a standard native title bar with traffic lights sitting
    // above the web content — they can never overlap the UI.
    titleBarStyle: 'default',
    webPreferences: {
      contextIsolation: true,
      nodeIntegration: false,
      preload: path.join(__dirname, 'preload.cjs'),
    },
    show: false,
  }))

  mainWindow.loadURL('http://localhost:7777')

  // Maximize on ready to fill screen
  mainWindow.once('ready-to-show', () => {
    mainWindow.maximize()
    mainWindow.show()
  })

  mainWindow.on('closed', () => {
    mainWindow = null
  })

  // On macOS, keep app running when window is closed
  mainWindow.on('close', (e) => {
    if (process.platform === 'darwin' && !app.isQuitting) {
      e.preventDefault()
      mainWindow.hide()
    }
  })
}

function createTray() {
  // Use a simple 16x16 template image or a bundled icon
  const iconPath = path.join(__dirname, 'icons', 'tray.png')
  let icon
  try {
    icon = nativeImage.createFromPath(iconPath)
    if (icon.isEmpty()) throw new Error('empty')
    // Template image: macOS automatically inverts for dark/light menu bar
    icon.setTemplateImage(true)
  } catch {
    icon = nativeImage.createEmpty()
  }

  tray = new Tray(icon)
  tray.setToolTip('PandoraBox')

  const contextMenu = Menu.buildFromTemplate([
    {
      label: 'Show PandoraBox',
      click: () => {
        if (mainWindow) {
          mainWindow.show()
          mainWindow.focus()
        } else {
          createWindow()
        }
      },
    },
    { type: 'separator' },
    {
      label: 'Open in Browser',
      click: () => shell.openExternal('http://localhost:7777'),
    },
    { type: 'separator' },
    {
      label: 'Quit',
      click: () => {
        app.isQuitting = true
        app.quit()
      },
    },
  ])

  tray.setContextMenu(contextMenu)
  tray.on('double-click', () => {
    if (mainWindow) {
      mainWindow.show()
      mainWindow.focus()
    }
  })
}

// Launcher IPC handlers
ipcMain.handle('launcher:get-recent-projects', async () => {
  const configPath = path.join(os.homedir(), '.pandorabox', 'config.json')
  const tempPath = path.join(os.homedir(), '.pandorabox', 'temp')

  let appCfg = { recent_projects: [], last_project: '' }
  try { appCfg = JSON.parse(fs.readFileSync(configPath, 'utf8')) } catch {}

  // Drop entries whose folder no longer exists and persist the cleaned list
  const allRecent = appCfg.recent_projects || []
  const existing = allRecent.filter(p => { try { return fs.existsSync(p) } catch { return false } })
  if (existing.length !== allRecent.length) {
    appCfg.recent_projects = existing
    try { fs.writeFileSync(configPath, JSON.stringify(appCfg, null, 2)) } catch {}
  }

  // Build project names map
  const projectNames = {}
  for (const p of existing) {
    try {
      const projJson = JSON.parse(fs.readFileSync(path.join(p, 'project.json'), 'utf8'))
      if (projJson.name) projectNames[p] = projJson.name
    } catch {}
  }

  // Resolve logo as a file:// URL in the main process (preload cannot use Node built-ins)
  const { pathToFileURL } = require('url')
  const logoSrc = pathToFileURL(path.join(__dirname, '..', 'dist', 'logo-trimmed.png')).href

  return {
    logoSrc,
    tempPath,
    recentProjects: existing,
    lastProject: appCfg.last_project || '',
    projectNames,
  }
})

// Remove a project from the recent list only — the project folder and its
// files are left untouched.
ipcMain.handle('launcher:remove-recent-project', async (_e, projectPath) => {
  const configPath = path.join(os.homedir(), '.pandorabox', 'config.json')
  let appCfg = { recent_projects: [], last_project: '' }
  try { appCfg = JSON.parse(fs.readFileSync(configPath, 'utf8')) } catch {}

  appCfg.recent_projects = (appCfg.recent_projects || []).filter(p => p !== projectPath)
  if (appCfg.last_project === projectPath) appCfg.last_project = ''

  try { fs.writeFileSync(configPath, JSON.stringify(appCfg, null, 2)) } catch {}
  return { ok: true }
})

ipcMain.handle('launcher:read-project-config', async (_e, projectPath) => {
  try {
    const cfg = JSON.parse(fs.readFileSync(path.join(projectPath, 'project.json'), 'utf8'))
    return {
      name: cfg.name,
      proxyPort: cfg.proxy?.port || 8080,
      mcpPort: cfg.mcp_port || 9090,
    }
  } catch {
    return { name: path.basename(projectPath), proxyPort: 8080, mcpPort: 9090 }
  }
})

ipcMain.handle('launcher:check-port', (_e, port) => new Promise((resolve) => {
  const srv = require('net').createServer()
  srv.once('error', () => resolve(false))
  srv.once('listening', () => { srv.close(); resolve(true) })
  srv.listen(port)
}))

ipcMain.handle('launcher:close', () => {
  launcherWindow?.close()
})

ipcMain.handle('launcher:launch', async (_e, { projectPath, proxyPort, mcpPort }) => {
  startBackend({ projectPath, proxyPort, mcpPort })
  try {
    await waitForBackend()
  } catch (e) {
    if (backendProcess) { backendProcess.kill(); backendProcess = null }
    return { error: 'Backend failed to start. Check that the selected ports are free.' }
  }
  launcherWindow?.close()
  launcherWindow = null
  createTray()
  createWindow()
  return { ok: true }
})

ipcMain.handle('cli:status', () => getCliStatus())
ipcMain.handle('cli:install', () => installCli())

// IPC handlers for native folder dialogs
ipcMain.handle('dialog:openFolder', async () => {
  const result = await dialog.showOpenDialog({ properties: ['openDirectory', 'createDirectory'] })
  return result.filePaths[0] ?? null
})

ipcMain.handle('dialog:newFolder', async () => {
  const result = await dialog.showSaveDialog({
    properties: ['createDirectory'],
    buttonLabel: 'Create Project Here',
  })
  return result.filePath ?? null
})

ipcMain.handle('body:decode', async (_event, payload) => {
  const source = Buffer.from(payload.base64, 'base64')
  const encodings = String(payload.encoding || '')
    .toLowerCase()
    .split(',')
    .map((value) => value.trim())
    .filter(Boolean)

  try {
    let decoded = source

    for (const encoding of encodings.reverse()) {
      if (encoding === 'identity') {
        continue
      }

      if (encoding === 'br') {
        decoded = zlib.brotliDecompressSync(decoded)
        continue
      }

      if (encoding === 'gzip' || encoding === 'x-gzip') {
        decoded = zlib.gunzipSync(decoded)
        continue
      }

      if (encoding === 'deflate') {
        decoded = zlib.inflateSync(decoded)
        continue
      }

      if (encoding === 'zstd') {
        if (typeof zlib.zstdDecompressSync !== 'function') {
          throw new Error('Zstandard decoding is unavailable in this Electron runtime')
        }
        decoded = zlib.zstdDecompressSync(decoded)
        continue
      }

      throw new Error(`Unsupported content-encoding: ${encoding}`)
    }

    return { base64: decoded.toString('base64') }
  } catch (error) {
    return {
      error: error instanceof Error ? error.message : 'Failed to decode body',
    }
  }
})

app.whenReady().then(() => {
  configureAppIdentity()
  createLauncher()

  app.on('activate', () => {
    if (mainWindow) mainWindow.show()
    else if (!launcherWindow) createLauncher()
  })
})

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit()
})

app.on('before-quit', () => {
  app.isQuitting = true
  if (backendProcess) {
    backendProcess.kill()
    backendProcess = null
  }
})
