import { ref } from 'vue'
import { http } from '@/api/http'

export type WatchKind = 'systemd' | 'docker'

export interface WatchRow {
  kind: WatchKind
  key: string
  name: string
  description: string
  added_at: string
  missing: boolean
  error: string | null
  id?: string
  state?: string
  active?: string
  sub?: string
}

const watched = ref<Set<string>>(new Set())

function mark(kind: WatchKind, key: string) {
  return `${kind}:${key}`
}

export function useWatchlist() {
  function isWatched(kind: WatchKind, key: string) {
    return watched.value.has(mark(kind, key))
  }

  async function loadWatched(): Promise<WatchRow[]> {
    const { data } = await http.get('/api/watch')
    const rows: WatchRow[] = data.items
    watched.value = new Set(rows.map((row) => mark(row.kind, row.key)))
    return rows
  }

  async function toggle(kind: WatchKind, key: string) {
    const id = mark(kind, key)
    const on = watched.value.has(id)
    const flip = (value: boolean) => {
      const next = new Set(watched.value)
      if (value) next.add(id)
      else next.delete(id)
      watched.value = next
    }
    flip(!on)
    try {
      const url = `/api/watch/${kind}/${encodeURIComponent(key)}`
      if (on) await http.delete(url)
      else await http.put(url)
    } catch {
      flip(on)
    }
  }

  return { isWatched, loadWatched, toggle }
}
