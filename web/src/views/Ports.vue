<script setup lang="ts">
import { onMounted, ref, watch } from 'vue'
import { http } from '@/api/http'
import { useAutoRefresh } from '@/composables/useAutoRefresh'

interface PortRow {
  protocol: 'tcp' | 'udp'
  local_addr: string
  port: number
  state: string
  pid: number | null
  process_name: string | null
}

const rows = ref<PortRow[]>([])
const loading = ref(false)
const proto = ref('')
const keyword = ref('')
let searchTimer: number | undefined

async function load() {
  loading.value = true
  try {
    const { data } = await http.get('/api/system/ports', {
      params: { proto: proto.value || undefined, q: keyword.value.trim() || undefined },
    })
    rows.value = data.ports
  } finally {
    loading.value = false
  }
}

watch(keyword, () => {
  window.clearTimeout(searchTimer)
  searchTimer = window.setTimeout(load, 300)
})

watch(proto, load)

const { enabled: autoRefresh, start: startAutoRefresh } = useAutoRefresh(load, 5000)

onMounted(() => {
  load()
  startAutoRefresh()
})
</script>

<template>
  <div>
    <div class="page-header">
      <h2>端口</h2>
      <div style="display: flex; align-items: center; gap: 12px">
        <el-input
          v-model="keyword"
          size="small"
          clearable
          placeholder="端口、PID 或进程名"
          style="width: 220px"
        />
        <span class="muted">监听中的 TCP / UDP 端口</span>
        <el-radio-group v-model="proto" size="small">
          <el-radio-button value="">全部</el-radio-button>
          <el-radio-button value="tcp">TCP</el-radio-button>
          <el-radio-button value="udp">UDP</el-radio-button>
        </el-radio-group>
        <el-button size="small" :loading="loading" @click="load()">刷新</el-button>
      </div>
    </div>

    <el-table
      v-loading="loading"
      :data="rows"
      stripe
      class="port-table"
      :empty-text="keyword.trim() || proto ? '没有匹配的端口' : '暂无数据'"
      style="width: 100%"
    >
      <el-table-column label="协议" width="100" align="center">
        <template #default="{ row }">
          <el-tag size="small" :type="row.protocol === 'tcp' ? '' : 'warning'">
            {{ row.protocol.toUpperCase() }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column prop="local_addr" label="监听地址" min-width="200" />
      <el-table-column prop="port" label="端口" width="120" align="center" />
      <el-table-column prop="state" label="状态" width="120" align="center" />
      <el-table-column label="PID" width="120" align="center">
        <template #default="{ row }">{{ row.pid ?? '-' }}</template>
      </el-table-column>
      <el-table-column label="进程名" min-width="200" show-overflow-tooltip>
        <template #default="{ row }">{{ row.process_name || '-' }}</template>
      </el-table-column>
    </el-table>
  </div>
</template>

<style scoped>
.port-table {
  font-size: 15px;
}
</style>
