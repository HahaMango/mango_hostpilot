<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import { http } from '@/api/http'
import LogViewer from '@/components/LogViewer.vue'

const route = useRoute()
const name = decodeURIComponent(String(route.params.name))
const detail = ref<Record<string, string> | null>(null)

async function loadDetail() {
  const { data } = await http.get(`/api/systemd/units/${encodeURIComponent(name)}`)
  detail.value = data
}

function activeType(state?: string) {
  if (state === 'active') return 'success'
  if (state === 'failed') return 'danger'
  return 'info'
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

onMounted(loadDetail)
</script>

<template>
  <div>
    <div class="page-header">
      <h2>
        服务详情
        <span class="unit-name">{{ name }}</span>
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
        <el-descriptions-item label="加载状态">
          <el-tag size="small" type="info">{{ detail.load_state }}</el-tag>
        </el-descriptions-item>
        <el-descriptions-item label="活动状态">
          <el-tag size="small" :type="activeType(detail.active_state)">{{ detail.active_state }}</el-tag>
        </el-descriptions-item>
        <el-descriptions-item label="子状态">
          <el-tag size="small" type="info">{{ detail.sub_state }}</el-tag>
        </el-descriptions-item>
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

    <LogViewer :url="`/api/systemd/units/${encodeURIComponent(name)}/logs`" />
  </div>
</template>

<style scoped>
.unit-name {
  margin-left: 10px;
  font-size: 15px;
  font-weight: 600;
  color: var(--el-color-primary);
}
</style>
