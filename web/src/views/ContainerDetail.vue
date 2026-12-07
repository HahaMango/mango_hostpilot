<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import { http } from '@/api/http'
import { openLogStream, type LogEntry, type LogStreamHandle } from '@/composables/useEventStream'

const route = useRoute()
const id = String(route.params.id)
const detail = ref<any>(null)
const logs = ref<LogEntry[]>([])
const streaming = ref(false)
const autoScroll = ref(true)
const logBox = ref<HTMLElement | null>(null)
let handle: LogStreamHandle | null = null

async function loadDetail() {
  const { data } = await http.get(`/api/docker/containers/${id}`)
  detail.value = data
}

async function loadLogs() {
  const { data } = await http.get(`/api/docker/containers/${id}/logs`, {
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
    `/api/docker/containers/${id}/logs/stream`,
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

async function action(verb: string) {
  await http.post(`/api/docker/containers/${id}/${verb}`)
  ElMessage.success('操作成功')
  await loadDetail()
}

async function remove() {
  await ElMessageBox.confirm('确定删除该容器？', '删除容器', { type: 'warning' })
  await http.delete(`/api/docker/containers/${id}`, { params: { force: true } })
  ElMessage.success('已删除')
}

onMounted(async () => {
  await Promise.all([loadDetail(), loadLogs()])
})

onBeforeUnmount(stopStream)
</script>

<template>
  <div>
    <div class="page-header">
      <h2>容器详情</h2>
      <div>
        <el-button @click="action('start')">启动</el-button>
        <el-button @click="action('stop')">停止</el-button>
        <el-button type="primary" @click="action('restart')">重启</el-button>
        <el-button @click="action('pause')">暂停</el-button>
        <el-button @click="action('unpause')">恢复</el-button>
        <el-button type="danger" @click="remove">删除</el-button>
      </div>
    </div>

    <el-card header="摘要" style="margin-bottom: 16px" v-if="detail">
      <el-descriptions :column="2" border size="small">
        <el-descriptions-item label="ID">{{ detail.id }}</el-descriptions-item>
        <el-descriptions-item label="名称">{{ detail.name }}</el-descriptions-item>
        <el-descriptions-item label="镜像">{{ detail.image }}</el-descriptions-item>
        <el-descriptions-item label="状态">{{ detail.status }}</el-descriptions-item>
        <el-descriptions-item label="启动时间">{{ detail.started_at || '-' }}</el-descriptions-item>
        <el-descriptions-item label="重启次数">{{ detail.restart_count ?? '-' }}</el-descriptions-item>
        <el-descriptions-item label="命令">
          {{ (detail.command ?? []).join(' ') || '-' }}
        </el-descriptions-item>
        <el-descriptions-item label="端口映射">
          <span class="mono">{{ JSON.stringify(detail.ports) }}</span>
        </el-descriptions-item>
        <el-descriptions-item label="环境变量" :span="2">
          <div class="mono" style="max-height: 120px; overflow: auto">
            <div v-for="item in detail.env ?? []" :key="item">{{ item }}</div>
          </div>
        </el-descriptions-item>
        <el-descriptions-item label="挂载点" :span="2">
          <div v-for="mount in detail.mounts ?? []" :key="mount.destination" class="mono">
            {{ mount.source }} → {{ mount.destination }}
          </div>
        </el-descriptions-item>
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
