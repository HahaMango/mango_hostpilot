<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { http } from '@/api/http'
import { useAutoRefresh } from '@/composables/useAutoRefresh'

interface ProcessRow {
  pid: number
  name: string
  cmdline: string
  state: string
  cpu_percent: number
  rss_bytes: number
}

const route = useRoute()
const router = useRouter()
const rows = ref<ProcessRow[]>([])
const ready = ref(false)
const cpuReady = ref(false)
const loading = ref(false)
const sortKey = ref<'cpu' | 'mem'>(route.query.sort === 'mem' ? 'mem' : 'cpu')
const keyword = ref('')
let searchTimer: number | undefined

const stateText: Record<string, string> = {
  R: '运行',
  S: '睡眠',
  D: '磁盘等待',
  Z: '僵尸',
  T: '已停止',
  I: '空闲',
}

const sortLabel = computed(() => (sortKey.value === 'cpu' ? 'CPU' : '内存'))

async function load() {
  if (loading.value) return
  loading.value = true
  try {
    const { data } = await http.get('/api/system/processes', {
      params: { sort: sortKey.value, limit: 30, q: keyword.value.trim() || undefined },
    })
    ready.value = data.ready
    cpuReady.value = data.cpu_ready
    rows.value = data.processes
  } finally {
    loading.value = false
  }
}

watch(keyword, () => {
  window.clearTimeout(searchTimer)
  searchTimer = window.setTimeout(load, 300)
})

function changeSort(key: 'cpu' | 'mem') {
  router.replace({ query: { ...route.query, sort: key } })
}

watch(
  () => route.query.sort,
  (value) => {
    const key = value === 'mem' ? 'mem' : 'cpu'
    if (key === sortKey.value) return
    sortKey.value = key
    load()
  },
)

const { enabled: autoRefresh, start: startAutoRefresh } = useAutoRefresh(load, 3000, true)

onMounted(() => {
  load()
  startAutoRefresh()
})

onBeforeUnmount(() => {
  window.clearTimeout(searchTimer)
})
</script>

<template>
  <div>
    <div class="page-header">
      <h2>进程</h2>
      <span class="muted">按{{ sortLabel }}降序，前 30 个</span>
    </div>

    <div class="toolbar">
      <el-input
        v-model="keyword"
        clearable
        placeholder="PID、名称或命令"
        style="width: 240px"
      />
      <el-radio-group
        :model-value="sortKey"
        @update:model-value="(v) => changeSort(v as 'cpu' | 'mem')"
      >
        <el-radio-button value="cpu">CPU</el-radio-button>
        <el-radio-button value="mem">内存</el-radio-button>
      </el-radio-group>
      <el-switch v-model="autoRefresh" active-text="自动刷新" />
      <el-button @click="load()">刷新</el-button>
    </div>

    <el-table
      :data="rows"
      stripe
      class="process-table"
      :empty-text="!ready ? '采样中，请稍候…' : keyword.trim() ? '没有匹配的进程' : '暂无数据'"
      style="width: 100%"
    >
      <el-table-column prop="pid" label="PID" width="200" />
      <el-table-column prop="name" label="名称" width="200" show-overflow-tooltip />
      <el-table-column label="命令" width="360" show-overflow-tooltip>
        <template #default="{ row }">{{ row.cmdline || `[${row.name}]` }}</template>
      </el-table-column>
      <el-table-column label="CPU" align="center">
        <template #default="{ row }">
          <span :class="{ 'sort-active': sortKey === 'cpu' }">
            {{ cpuReady ? `${row.cpu_percent.toFixed(1)}%` : '采样中…' }}
          </span>
        </template>
      </el-table-column>
      <el-table-column label="内存" align="center">
        <template #default="{ row }">
          <span :class="{ 'sort-active': sortKey === 'mem' }">
            {{ (row.rss_bytes / 1024 / 1024).toFixed(1) }} MB
          </span>
        </template>
      </el-table-column>
      <el-table-column label="状态" align="center">
        <template #default="{ row }">{{ stateText[row.state] ?? row.state }}</template>
      </el-table-column>
    </el-table>
  </div>
</template>

<style scoped>
.process-table {
  font-size: 15px;
}

.sort-active {
  font-weight: 600;
  color: #5b5bd6;
}
</style>
