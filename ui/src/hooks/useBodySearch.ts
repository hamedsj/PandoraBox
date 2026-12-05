import { useEffect, useRef, useState } from 'react'
import { api } from '@/api/client'
import { useProxyStore } from '@/store/proxy'
import type { RequestFilters } from '@/store/proxy'
import type { BodyMatch } from '@/lib/requestFilters'

/**
 * Resolves res.body search server-side. The in-memory request list keeps the
 * request body but drops the response body (the memory hog), so a res.body
 * search can no longer grep the client list. This hook calls the backend
 * `/requests/grep` endpoint (which greps decoded response bodies in SQLite) and
 * returns the set of matching request ids for filterRequests / searchMatchScopes.
 *
 * req.body search stays fully client-side (the request body is kept), so this
 * hook only fires when the res.body scope is active. Returns null otherwise.
 */
export function useBodySearch(filters: RequestFilters): BodyMatch {
  const projectPath = useProxyStore((s) => s.project?.path)
  const [match, setMatch] = useState<BodyMatch>(null)
  const seq = useRef(0)

  const term = filters.search
  const scopes = filters.searchScope
  const active = term !== '' && (scopes.length === 0 || scopes.includes('res.body'))

  useEffect(() => {
    if (!active) {
      setMatch(null)
      return
    }
    const mySeq = ++seq.current
    const handle = setTimeout(() => {
      api.requests
        .grep({
          q: term,
          scope: 'response',
          ...(filters.useRegex ? { regex: true } : {}),
          ...(filters.caseInsensitive ? {} : { case: true }),
          limit: 5000,
        })
        .then((res) => {
          // Drop stale responses (a newer query superseded this one).
          if (mySeq !== seq.current) return
          setMatch({ ids: new Set(res.matches.map((m) => m.id)) })
        })
        .catch(() => {
          if (mySeq === seq.current) setMatch({ ids: new Set() })
        })
    }, 250)
    return () => clearTimeout(handle)
  }, [active, term, filters.useRegex, filters.caseInsensitive, projectPath])

  return active ? match : null
}
