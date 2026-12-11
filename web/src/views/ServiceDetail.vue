<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import { http } from '@/api/http'
import { useLogPager } from '@/composables/useLogPager'

const route = useRoute()
const name = decodeURIComponent(String(route.params.name))
const detail = ref<Record<string, string> | null>(null)
const logDate = ref<string | null>(null)
const logView = ref<HTMLElement | null>(null)
const { logs, hasMore, loading, reload: loadLogs, onScroll } = useLogPager(
  `/api/systemd/units/${encodeURIComponent(name)}/logs`,
  logDate,
  logView,
)

async function loadDetail() {
  const { data } = await http.get(`/api/systemd/units/${encodeURIComponent(name)}`)
  detail.value = data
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
            <el-date-picker
              v-model="logDate"
              type="date"
              value-format="YYYY-MM-DD"
              placeholder="今天"
              clearable
              @change="loadLogs"
            />
            <el-button size="small" @click="loadLogs">刷新</el-button>
          </div>
        </div>
      </template>
      <div ref="logView" class="log-view" @scroll="onScroll">
        <div v-if="loading" class="muted">加载中...</div>
        <div v-else-if="!hasMore && logs.length" class="muted">已到最早日志</div>
        <div v-for="(line, index) in logs" :key="index" class="log-line">
          <span class="log-time">{{ line.time }}</span>
          <span class="log-source">{{ line.source }}</span>
          <span class="log-message">{{ line.message }}</span>
        </div>
        <div v-if="!logs.length && !loading" class="muted">暂无日志</div>
      </div>
    </el-card>
  </div>
</template>
