import { onBeforeUnmount, ref, watch } from 'vue'

const enabled = ref(false)

export function useAutoRefresh(load: () => unknown, intervalMs: number) {
  let timer: number | undefined

  function stop() {
    if (timer !== undefined) {
      window.clearInterval(timer)
      timer = undefined
    }
  }

  function start() {
    stop()
    if (enabled.value) timer = window.setInterval(load, intervalMs)
  }

  watch(enabled, start)
  onBeforeUnmount(stop)

  return { enabled, start }
}
