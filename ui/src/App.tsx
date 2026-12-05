import { lazy, Suspense } from 'react'
import { BrowserRouter, Routes, Route, Navigate } from 'react-router-dom'
import { MainLayout } from '@/components/layout/MainLayout'
import { ThemeProvider } from '@/components/ThemeProvider'
// History is the landing route and the heaviest-used view: keep it eager so the
// first paint has no lazy-chunk round-trip. Every other page is a separate
// chunk loaded on first navigation, which shrinks the initial bundle and the
// webview's cold-start memory.
import { HistoryPage } from '@/pages/HistoryPage'
import { LauncherPage } from '@/pages/LauncherPage'
import { ProjectLauncher } from '@/pages/ProjectLauncher'

const named = <T extends Record<string, unknown>>(p: Promise<T>, key: keyof T) =>
  p.then((m) => ({ default: m[key] as React.ComponentType }))

const InterceptPage = lazy(() => named(import('@/pages/InterceptPage'), 'InterceptPage'))
const ReplayPage = lazy(() => named(import('@/pages/ReplayPage'), 'ReplayPage'))
const SettingsPage = lazy(() => named(import('@/pages/SettingsPage'), 'SettingsPage'))
const ScopePage = lazy(() => named(import('@/pages/ScopePage'), 'ScopePage'))
const SitemapPage = lazy(() => named(import('@/pages/SitemapPage'), 'SitemapPage'))
const MatchReplacePage = lazy(() => named(import('@/pages/MatchReplacePage'), 'MatchReplacePage'))
const FlowsPage = lazy(() => named(import('@/pages/FlowsPage'), 'FlowsPage'))
const OrganizerPage = lazy(() => named(import('@/pages/OrganizerPage'), 'OrganizerPage'))
const IntruderPage = lazy(() => named(import('@/pages/IntruderPage'), 'IntruderPage'))
const CollaboratorPage = lazy(() => named(import('@/pages/CollaboratorPage'), 'CollaboratorPage'))
const ConverterPage = lazy(() => named(import('@/pages/ConverterPage'), 'ConverterPage'))

// Detect launcher window by presence of the preload bridge (set before any page JS runs)
const isLauncherMode = typeof (window as any).launcher !== 'undefined'

export default function App() {
  if (isLauncherMode) {
    return (
      <ThemeProvider>
        <LauncherPage />
      </ThemeProvider>
    )
  }

  return (
    <ThemeProvider>
      <BrowserRouter>
        <Suspense fallback={null}>
          <Routes>
            {/* Startup project chooser (the native shell opens here). Full-screen,
                outside the sidebar layout. */}
            <Route path="/launcher" element={<ProjectLauncher />} />
            <Route element={<MainLayout />}>
              <Route index element={<Navigate to="/history" replace />} />
              <Route path="/history" element={<HistoryPage />} />
              <Route path="/intercept" element={<InterceptPage />} />
              <Route path="/replay" element={<ReplayPage />} />
              <Route path="/flows" element={<FlowsPage />} />
              <Route path="/organizer" element={<OrganizerPage />} />
              <Route path="/intruder" element={<IntruderPage />} />
              <Route path="/collaborator" element={<CollaboratorPage />} />
              <Route path="/converter" element={<ConverterPage />} />
              <Route path="/sitemap" element={<SitemapPage />} />
              <Route path="/scope" element={<ScopePage />} />
              <Route path="/match-replace" element={<MatchReplacePage />} />
              <Route path="/settings" element={<SettingsPage />} />
            </Route>
          </Routes>
        </Suspense>
      </BrowserRouter>
    </ThemeProvider>
  )
}
