<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import { http } from '@/api/http'
import { openLogStream, type LogEntry, type LogStreamHandle } from '@/composables/useEventStream'

const route = useRoute()
const name = decodeURIComponent(String(route.params.name))
const detail = ref<Record<string, string> | null>(null)
const logs = ref<LogEntry[]>([])
const streaming = ref(false)
const autoScroll = ref(true)
const logBox = ref<HTMLElement | null>(null)
let handle: LogStreamHandle | null = null

async function loadDetail() {
  const { data } = await http.get(`/api/systemd/units/${encodeURIComponent(name)}`)
  detail.value = data
}

async function loadLogs() {
  const { data } = await http.get(`/api/systemd/units/${encodeURIComponent(name)}/logs`, {
    params: { lines: 200 },
  })
  logs.value = data.lines
  scrollToBottom()
}

function scrollToBottom() {
  if (!autoScroll.value) return
  nextTick(() => {
    if (logBox.value) logBox.value.scrollTop = logBox.value.scrollHeight
  })
}

function startStream() {
  if (streaming.value) return
  streaming.value = true
  handle = openLogStream(
    `/api/systemd/units/${encodeURIComponent(name)}/logs/stream`,
    (entry) => {
      logs.value.push(entry)
      if (logs.value.length > 2000) logs.value.splice(0, logs.value.length - 2000)
      scrollToBottom()
    },
    (message) => ElMessage.error(message),
    () => {
      handle = null
      streaming.value = false
    },
  )
}

function stopStream() {
  handle?.close()
  handle = null
  streaming.value = false
}

function formatBytes(size: number) {
  const units = ['B', 'KB', 'MB', 'GB']
  let value = size
  let index = 0
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024
    index += 1
  }
  return `${value.toFixed(1)} ${units[index]}`
}

function formatMemory(raw?: string) {
  if (!raw || raw === '[not set]' || raw === '18446744073709551615') return '-'
  const size = Number(raw)
  if (!Number.isFinite(size)) return '-'
  return formatBytes(size)
}

async function action(verb: string) {
  await http.post(`/api/systemd/units/${encodeURIComponent(name)}/${verb}`)
  ElMessage.success('操作成功')
  await loadDetail()
}

onMounted(async () => {
  await Promise.all([loadDetail(), loadLogs()])
})

onBeforeUnmount(stopStream)
</script>

<template>
  <div>
    <div class="page-header">
      <h2>
        服务详情
        <span class="muted" style="font-size: 13px">{{ name }}</span>
      </h2>
      <div>
        <el-button @click="action('start')">启动</el-button>
        <el-button @click="action('stop')">停止</el-button>
        <el-button type="primary" @click="action('restart')">重启</el-button>
        <el-button @click="action('reload')">重载</el-button>
      </div>
    </div>

    <el-card header="属性" style="margin-bottom: 16px" v-if="detail">
      <el-descriptions :column="2" border size="small">
        <el-descriptions-item label="描述">{{ detail.description }}</el-descriptions-item>
        <el-descriptions-item label="加载状态">{{ detail.load_state }}</el-descriptions-item>
        <el-descriptions-item label="活动状态">{{ detail.active_state }}</el-descriptions-item>
        <el-descriptions-item label="子状态">{{ detail.sub_state }}</el-descriptions-item>
        <el-descriptions-item label="开机自启">{{ detail.unit_file_state || '-' }}</el-descriptions-item>
        <el-descriptions-item label="主进程 PID">{{ detail.main_pid || '-' }}</el-descriptions-item>
        <el-descriptions-item label="启动时间">
          {{ detail.exec_main_start_timestamp || '-' }}
        </el-descriptions-item>
        <el-descriptions-item label="内存占用">
          {{ formatMemory(detail.memory_current) }}
        </el-descriptions-item>
        <el-descriptions-item label="任务数">{{ detail.tasks_current || '-' }}</el-descriptions-item>
        <el-descriptions-item label="单元文件">{{ detail.fragment_path || '-' }}</el-descriptions-item>
      </el-descriptions>
    </el-card>

    <el-card>
      <template #header>
        <div style="display: flex; align-items: center; justify-content: space-between">
          <span>日志</span>
          <div style="display: flex; align-items: center; gap: 12px">
            <el-checkbox v-model="autoScroll">自动滚动</el-checkbox>
            <el-button size="small" @click="loadLogs">刷新历史</el-button>
            <el-button size="small" :type="streaming ? 'danger' : 'primary'" @click="streaming ? stopStream() : startStream()">
              {{ streaming ? '停止实时' : '实时日志' }}
            </el-button>
          </div>
        </div>
      </template>
      <div class="log-view" ref="logBox">
        <div v-for="(line, index) in logs" :key="index" class="log-line">
          <span class="log-time">{{ line.time }}</span>
          <span class="log-source">{{ line.source }}</span>
          <span class="log-message">{{ line.message }}</span>
        </div>
        <div v-if="!logs.length" class="muted">暂无日志</div>
      </div>
    </el-card>
  </div>
</template>
