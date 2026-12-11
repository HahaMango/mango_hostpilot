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

export function useLogPager(url: string, date: Ref<string | null>, view: Ref<HTMLElement | null>) {
  const logs = ref<LogEntry[]>([])
  const hasMore = ref(false)
  const nextBefore = ref<string | null>(null)
  const loading = ref(false)

  async function fetchPage(before?: string): Promise<LogPage> {
    const { data } = await http.get<LogPage>(url, {
      params: { date: date.value || undefined, before, limit: PAGE_SIZE },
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

  return { logs, hasMore, loading, reload, loadOlder, onScroll }
}
