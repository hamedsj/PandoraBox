import { useEffect } from 'react'
import { api } from '@/api/client'
import type { Request } from '@/api/client'
import { useProxyStore } from '@/store/proxy'

export function useRequests() {
  const setRequests   = useProxyStore((s) => s.setRequests)
  // Only fields the server can filter natively (exact/LIKE on indexed columns).
  // Search is intentionally excluded: the server only checks host/path/query, but the
  // client-side filterRequests also checks headers and bodies. Passing search to the
  // server would pre-filter out valid matches before the client ever sees them.
  const host        = useProxyStore((s) => s.filters.host)
  const method      = useProxyStore((s) => s.filters.method)
  // Re-fetch whenever the active project changes so switching projects always
  // loads the correct history — even when filter values stay the same.
  const projectPath = useProxyStore((s) => s.project?.path)

  useEffect(() => {
    if (!projectPath) return
    let cancelled = false

    async function loadRecentRequests() {
      // Keyset pagination (before_id), newest-first, bounded to the store's
      // in-memory cap. On a large project this loads only the most recent slice
      // instead of every row via deep OFFSET scans — faster open, bounded memory.
      const pageSize = 500
      const maxLoad = 2000
      const params: Record<string, string | number> = {}
      if (host)   params.host   = host
      if (method) params.method = method

      const requests: Request[] = []
      let beforeId: number | undefined

      while (requests.length < maxLoad) {
        const page = await api.requests.list({
          ...params,
          limit: pageSize,
          ...(beforeId ? { before_id: beforeId } : {}),
        })
        if (cancelled) return
        const got = page.requests || []
        if (got.length === 0) break
        requests.push(...got)
        // Rows come back id-descending; the last one holds the smallest id.
        beforeId = got[got.length - 1].id
        if (got.length < pageSize) break
      }

      if (!cancelled) setRequests(requests.slice(0, maxLoad))
    }

    loadRecentRequests().catch(console.error)
    return () => { cancelled = true }
  }, [host, method, setRequests, projectPath])
}
