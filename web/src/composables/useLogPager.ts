import { nextTick, ref, type Ref } from 'vue'
import { http } from '@/api/http'
import type { LogEntry } from '@/composables/useEventStream'

export interface LogPage {
  lines: LogEntry[]
  has_more: boolean
  next_before: string | null
}

const PAGE_SIZE = 200
const TOP_THRESHOLD = 40

function todayText() {
  const now = new Date()
  const month = String(now.getMonth() + 1).padStart(2, '0')
  const day = String(now.getDate()).padStart(2, '0')
  return `${now.getFullYear()}-${month}-${day}`
}

function dayBounds(text: string) {
  const [year, month, day] = text.split('-').map(Number)
  return {
    since: new Date(year, month - 1, day).getTime(),
    until: new Date(year, month - 1, day + 1).getTime(),
  }
}

export function useLogPager(url: string, view: Ref<HTMLElement | null>) {
  const date = ref(todayText())
  const keyword = ref('')
  const logs = ref<LogEntry[]>([])
  const hasMore = ref(false)
  const nextBefore = ref<string | null>(null)
  const loading = ref(false)

  async function fetchPage(before?: string): Promise<LogPage> {
    const { since, until } = dayBounds(date.value)
    const { data } = await http.get<LogPage>(url, {
      params: {
        since,
        until,
        keyword: keyword.value.trim() || undefined,
        before,
        limit: PAGE_SIZE,
      },
    })
    return data
  }

  function scrollToBottom() {
    if (view.value) view.value.scrollTop = view.value.scrollHeight
  }

  async function fillViewport() {
    await nextTick()
    const el = view.value
    if (el && hasMore.value && el.scrollHeight <= el.clientHeight) {
      await loadOlder()
    }
  }

  async function reload() {
    loading.value = true
    try {
      const page = await fetchPage()
      logs.value = page.lines
      hasMore.value = page.has_more
      nextBefore.value = page.next_before
    } finally {
      loading.value = false
    }
    await nextTick()
    scrollToBottom()
    await fillViewport()
  }

  async function loadOlder() {
    if (loading.value || !hasMore.value || !nextBefore.value) return
    const el = view.value
    const prevHeight = el?.scrollHeight ?? 0
    loading.value = true
    try {
      const page = await fetchPage(nextBefore.value)
      logs.value = [...page.lines, ...logs.value]
      hasMore.value = page.has_more
      nextBefore.value = page.next_before
    } finally {
      loading.value = false
    }
    await nextTick()
    if (el) el.scrollTop += el.scrollHeight - prevHeight
    await fillViewport()
  }

  function onScroll() {
    if (view.value && view.value.scrollTop < TOP_THRESHOLD) loadOlder()
  }

  return { date, keyword, logs, hasMore, loading, reload, onScroll }
}
