<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { http } from '@/api/http'

interface SystemInfo {
  hostname: string
  os: string
  kernel: string
  uptime_seconds: number
  systemd: { available: boolean; version_major: number }
  docker: { available: boolean; version: string; error?: string }
}

const info = ref<SystemInfo | null>(null)
const systemdSummary = ref({ failed: 0, total: 0 })
const dockerSummary = ref({ running: 0, exited: 0, paused: 0, created: 0, total: 0 })
let timer: number | undefined

async function load() {
  const [infoRes, systemdRes, dockerRes] = await Promise.allSettled([
    http.get('/api/system/info'),
    http.get('/api/systemd/summary'),
    http.get('/api/docker/summary'),
  ])
  if (infoRes.status === 'fulfilled') info.value = infoRes.value.data
  if (systemdRes.status === 'fulfilled') systemdSummary.value = systemdRes.value.data
  if (dockerRes.status === 'fulfilled') dockerSummary.value = dockerRes.value.data
}

function formatUptime(seconds: number) {
  const days = Math.floor(seconds / 86400)
  const hours = Math.floor((seconds % 86400) / 3600)
  const minutes = Math.floor((seconds % 3600) / 60)
  return `${days} 天 ${hours} 小时 ${minutes} 分`
}

onMounted(() => {
  load()
  timer = window.setInterval(load, 3000)
})

onBeforeUnmount(() => {
  if (timer) window.clearInterval(timer)
})
</script>

<template>
  <div>
    <div class="page-header">
      <h2>概览</h2>
      <span class="muted">每 3 秒自动刷新</span>
    </div>

    <div class="stat-grid" v-if="info">
      <el-card>
        <div class="muted">主机名</div>
        <div class="stat-value">{{ info.hostname }}</div>
      </el-card>
      <el-card>
        <div class="muted">运行时长</div>
        <div class="stat-value" style="font-size: 18px">
          {{ formatUptime(info.uptime_seconds) }}
        </div>
      </el-card>
      <el-card>
        <div class="muted">服务异常</div>
        <div class="stat-value" :style="{ color: systemdSummary.failed ? '#f56c6c' : '' }">
          {{ systemdSummary.failed }} / {{ systemdSummary.total }}
        </div>
      </el-card>
      <el-card>
        <div class="muted">运行中容器</div>
        <div class="stat-value">{{ dockerSummary.running }} / {{ dockerSummary.total }}</div>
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
          <el-descriptions :column="2" border>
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
        </el-card>
      </el-col>
    </el-row>
  </div>
</template>
