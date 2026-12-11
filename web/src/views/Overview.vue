<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { http } from '@/api/http'
import { useAutoRefresh } from '@/composables/useAutoRefresh'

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

interface WatchItem {
  kind: 'systemd' | 'docker'
  missing: boolean
  error: string | null
  active?: string
  state?: string
}

const info = ref<SystemInfo | null>(null)
const watchSummary = ref<{ running: number; total: number } | null>(null)
const dockerSummary = ref<DockerSummary | null>(null)
const loading = ref(false)
const firstLoad = ref(true)

function isRunning(item: WatchItem) {
  if (item.missing || item.error) return false
  return item.kind === 'systemd' ? item.active === 'active' : item.state === 'running'
}

async function load() {
  loading.value = true
  try {
    const [infoRes, watchRes] = await Promise.allSettled([
      http.get('/api/system/info', { silent: true }),
      http.get('/api/watch', { silent: true }),
    ])
    if (infoRes.status === 'fulfilled') info.value = infoRes.value.data
    if (watchRes.status === 'fulfilled') {
      const items: WatchItem[] = watchRes.value.data.items
      watchSummary.value = { running: items.filter(isRunning).length, total: items.length }
    }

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
  } finally {
    loading.value = false
    firstLoad.value = false
  }
}

function formatUptime(seconds: number) {
  const days = Math.floor(seconds / 86400)
  const hours = Math.floor((seconds % 86400) / 3600)
  const minutes = Math.floor((seconds % 3600) / 60)
  return `${days} 天 ${hours} 小时 ${minutes} 分`
}

const { enabled: autoRefresh, start: startAutoRefresh } = useAutoRefresh(load, 3000)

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
    </div>
  </div>
</template>
