<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { http } from '@/api/http'
import { useAutoRefresh } from '@/composables/useAutoRefresh'
import { useWatchlist, type WatchRow } from '@/composables/useWatchlist'

interface SystemInfo {
  hostname: string
  os: string
  kernel: string
  uptime_seconds: number
  systemd: { available: boolean; version_major: number }
  docker: { available: boolean; version: string; error?: string }
}

interface DockerSummary {
  running: number
  exited: number
  paused: number
  created: number
  total: number
}

interface SystemMetrics {
  cpu_percent: number
  mem_total: number
  mem_used: number
  mem_percent: number
}

const info = ref<SystemInfo | null>(null)
const metrics = ref<SystemMetrics | null>(null)
const watchRows = ref<WatchRow[]>([])
const watchSummary = ref<{ running: number; total: number } | null>(null)
const dockerSummary = ref<DockerSummary | null>(null)
const loading = ref(false)
const firstLoad = ref(true)
const { toggle } = useWatchlist()

function isRunning(item: WatchRow) {
  if (item.missing || item.error) return false
  return item.kind === 'systemd' ? item.active === 'active' : item.state === 'running'
}

function detailPath(row: WatchRow) {
  if (row.missing || row.error) return ''
  if (row.kind === 'systemd') return `/services/${encodeURIComponent(row.key)}`
  return row.id ? `/containers/${row.id}` : ''
}

function statusOf(row: WatchRow) {
  return row.kind === 'systemd' ? row.active : row.state
}

function tagType(row: WatchRow) {
  const status = statusOf(row)
  if (status === 'active' || status === 'running') return 'success'
  if (status === 'failed') return 'danger'
  if (status === 'paused') return 'warning'
  return 'info'
}

function detailText(row: WatchRow) {
  if (row.error) return row.error
  if (row.missing) return '未找到该项，可能已被删除或改名'
  return row.kind === 'systemd' ? row.sub ?? '-' : '-'
}

async function unwatch(row: WatchRow) {
  await toggle(row.kind, row.key)
  await load()
}

async function loadSystem() {
  const [infoRes, metricsRes] = await Promise.allSettled([
    http.get('/api/system/info', { silent: true }),
    http.get('/api/system/metrics', { silent: true }),
  ])
  if (infoRes.status === 'fulfilled') info.value = infoRes.value.data
  if (metricsRes.status === 'fulfilled') metrics.value = metricsRes.value.data
  else metrics.value = null

  // Docker 不可用时跳过汇总请求，避免轮询反复报错；恢复后由 info 探测自动带回
  if (!info.value?.docker.available) {
    dockerSummary.value = null
    return
  }
  try {
    const { data } = await http.get('/api/docker/summary', { silent: true })
    dockerSummary.value = data
  } catch {
    dockerSummary.value = null
  }
}

async function loadWatch() {
  try {
    const { data } = await http.get('/api/watch', { silent: true })
    const items: WatchRow[] = data.items
    watchRows.value = items
    watchSummary.value = { running: items.filter(isRunning).length, total: items.length }
  } catch {
    // 保留上一次的关注数据
  }
}

async function load() {
  loading.value = true
  try {
    await Promise.all([loadSystem(), loadWatch()])
  } finally {
    loading.value = false
    firstLoad.value = false
  }
}

const router = useRouter()

function openProcesses(sort: 'cpu' | 'mem') {
  router.push({ path: '/processes', query: { sort } })
}

function formatBytes(bytes: number) {
  return `${(bytes / 1024 ** 3).toFixed(1)} GB`
}

function formatUptime(seconds: number) {
  const days = Math.floor(seconds / 86400)
  const hours = Math.floor((seconds % 86400) / 3600)
  const minutes = Math.floor((seconds % 3600) / 60)
  return `${days} 天 ${hours} 小时 ${minutes} 分`
}

const { enabled: autoRefresh, start: startAutoRefresh } = useAutoRefresh(loadSystem, 3000)

onMounted(() => {
  load()
  startAutoRefresh()
})
</script>

<template>
  <div>
    <div class="page-header">
      <h2>
        概览
        <el-icon v-if="loading && !firstLoad" class="is-loading muted" style="vertical-align: -2px">
          <svg viewBox="0 0 24 24" width="14" height="14">
            <circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="3" stroke-dasharray="40 20" />
          </svg>
        </el-icon>
      </h2>
      <div style="display: flex; align-items: center; gap: 12px">
        <el-switch v-model="autoRefresh" active-text="自动刷新" />
        <span v-if="autoRefresh" class="muted">每 3 秒自动刷新</span>
        <el-button size="small" :loading="loading" @click="load()">刷新</el-button>
      </div>
    </div>

    <div v-loading="firstLoad" style="min-height: 240px">
      <div class="stat-grid" v-if="info">
        <el-card>
          <div class="stat-label">主机名</div>
          <div class="stat-value">{{ info.hostname }}</div>
        </el-card>
        <el-card>
          <div class="stat-label">运行时长</div>
          <div class="stat-value">{{ formatUptime(info.uptime_seconds) }}</div>
        </el-card>
        <el-card>
          <div class="stat-label">关注运行中 / 总数</div>
          <div class="stat-value">
            {{ watchSummary ? `${watchSummary.running} / ${watchSummary.total}` : '—' }}
          </div>
        </el-card>
        <el-card
          class="clickable-card"
          role="button"
          tabindex="0"
          @click="openProcesses('cpu')"
          @keydown.enter="openProcesses('cpu')"
        >
          <div class="stat-label">CPU 占用</div>
          <div class="stat-value">
            {{ metrics ? `${metrics.cpu_percent.toFixed(1)}%` : '—' }}
          </div>
          <el-progress
            v-if="metrics"
            :percentage="Math.min(100, Math.round(metrics.cpu_percent))"
            :show-text="false"
            :stroke-width="6"
            style="margin-top: 8px"
          />
        </el-card>
        <el-card
          class="clickable-card"
          role="button"
          tabindex="0"
          @click="openProcesses('mem')"
          @keydown.enter="openProcesses('mem')"
        >
          <div class="stat-label">内存占用</div>
          <div class="stat-value">
            {{ metrics ? `${metrics.mem_percent.toFixed(1)}%` : '—' }}
          </div>
          <el-progress
            v-if="metrics"
            :percentage="Math.min(100, Math.round(metrics.mem_percent))"
            :show-text="false"
            :stroke-width="6"
            style="margin-top: 8px"
          />
          <div v-if="metrics" class="muted" style="margin-top: 4px">
            {{ formatBytes(metrics.mem_used) }} / {{ formatBytes(metrics.mem_total) }}
          </div>
        </el-card>
      </div>

      <el-row :gutter="16" style="margin-top: 16px">
        <el-col :span="12">
          <el-card header="系统">
            <el-descriptions :column="1" border v-if="info">
              <el-descriptions-item label="操作系统">{{ info.os }}</el-descriptions-item>
              <el-descriptions-item label="内核">{{ info.kernel }}</el-descriptions-item>
              <el-descriptions-item label="systemd">
                <el-tag v-if="info.systemd.available" type="success">
                  v{{ info.systemd.version_major }}
                </el-tag>
                <el-tag v-else type="danger">不可用</el-tag>
              </el-descriptions-item>
              <el-descriptions-item label="Docker">
                <el-tag v-if="info.docker.available" type="success">
                  {{ info.docker.version }}
                </el-tag>
                <el-tag v-else type="danger">{{ info.docker.error || '不可用' }}</el-tag>
              </el-descriptions-item>
            </el-descriptions>
          </el-card>
        </el-col>
        <el-col :span="12">
          <el-card header="容器状态">
            <el-descriptions :column="2" border v-if="dockerSummary">
              <el-descriptions-item label="运行中">
                {{ dockerSummary.running }}
              </el-descriptions-item>
              <el-descriptions-item label="已停止">
                {{ dockerSummary.exited }}
              </el-descriptions-item>
              <el-descriptions-item label="暂停">{{ dockerSummary.paused }}</el-descriptions-item>
              <el-descriptions-item label="已创建">
                {{ dockerSummary.created }}
              </el-descriptions-item>
            </el-descriptions>
            <div v-else class="muted">Docker 不可用</div>
          </el-card>
        </el-col>
      </el-row>

      <el-card header="关注" style="margin-top: 16px">
        <el-table :data="watchRows" size="small" stripe>
          <el-table-column label="类型" width="90">
            <template #default="{ row }">
              <el-tag size="small" :type="row.kind === 'systemd' ? 'primary' : 'success'">
                {{ row.kind === 'systemd' ? '服务' : '容器' }}
              </el-tag>
            </template>
          </el-table-column>
          <el-table-column label="名称" min-width="200">
            <template #default="{ row }">
              <el-link v-if="detailPath(row)" type="primary" @click="router.push(detailPath(row))">
                {{ row.name }}
              </el-link>
              <span v-else>{{ row.name }}</span>
            </template>
          </el-table-column>
          <el-table-column prop="description" label="描述" min-width="220" show-overflow-tooltip />
          <el-table-column label="状态" width="110">
            <template #default="{ row }">
              <el-tag v-if="row.error" type="warning" size="small">未知</el-tag>
              <el-tag v-else-if="row.missing" type="info" size="small">不存在</el-tag>
              <el-tag v-else :type="tagType(row)" size="small">{{ statusOf(row) }}</el-tag>
            </template>
          </el-table-column>
          <el-table-column label="子状态 / 状态说明" min-width="220" show-overflow-tooltip>
            <template #default="{ row }">{{ detailText(row) }}</template>
          </el-table-column>
          <el-table-column label="操作" width="120">
            <template #default="{ row }">
              <el-button size="small" type="danger" plain @click="unwatch(row)">取消关注</el-button>
            </template>
          </el-table-column>
          <template #empty>
            <div style="padding: 24px 0">
              <div>暂无关注</div>
              <div class="muted" style="margin-top: 6px">可在服务页或容器页点击星标添加关注</div>
            </div>
          </template>
        </el-table>
      </el-card>
    </div>
  </div>
</template>
