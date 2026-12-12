<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useLogPager } from '@/composables/useLogPager'

const props = defineProps<{ url: string }>()
const logView = ref<HTMLElement | null>(null)
const { date, keyword, logs, hasMore, loading, reload, onScroll } = useLogPager(
  props.url,
  logView,
)

const tzLabel = (() => {
  const minutes = -new Date().getTimezoneOffset()
  const sign = minutes >= 0 ? '+' : '-'
  const abs = Math.abs(minutes)
  const hh = String(Math.floor(abs / 60)).padStart(2, '0')
  const mm = String(abs % 60).padStart(2, '0')
  return `UTC${sign}${hh}:${mm}`
})()

function formatTime(ms: number | null) {
  if (ms === null) return '-'
  const d = new Date(ms)
  const p = (n: number, w = 2) => String(n).padStart(w, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}.${p(d.getMilliseconds(), 3)}`
}

onMounted(reload)
</script>

<template>
  <el-card>
    <template #header>
      <div style="display: flex; align-items: center; justify-content: space-between">
        <span>日志 <span class="muted">（{{ tzLabel }}）</span></span>
        <div style="display: flex; align-items: center; gap: 12px">
          <el-input
            v-model="keyword"
            placeholder="关键词"
            clearable
            style="width: 220px"
            @keyup.enter="reload"
            @clear="reload"
          />
          <el-date-picker
            v-model="date"
            type="date"
            value-format="YYYY-MM-DD"
            @change="reload"
          />
          <el-button size="small" @click="reload">刷新</el-button>
        </div>
      </div>
    </template>
    <div ref="logView" class="log-view" @scroll="onScroll">
      <div v-if="loading" class="muted">加载中...</div>
      <div v-else-if="!hasMore && logs.length" class="muted">已到最早日志</div>
      <div v-for="(line, index) in logs" :key="index" class="log-line">
        <span class="log-time">{{ formatTime(line.time) }}</span>
        <span class="log-source">{{ line.source }}</span>
        <span class="log-message">{{ line.message }}</span>
      </div>
      <div v-if="!logs.length && !loading" class="muted">暂无日志</div>
    </div>
  </el-card>
</template>
