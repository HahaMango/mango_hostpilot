<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useAutoRefresh } from '@/composables/useAutoRefresh'
import { useWatchlist, type WatchRow } from '@/composables/useWatchlist'

const router = useRouter()
const { loadWatched, toggle } = useWatchlist()
const rows = ref<WatchRow[]>([])
const loading = ref(false)

async function load() {
  loading.value = true
  try {
    rows.value = await loadWatched()
  } finally {
    loading.value = false
  }
}

async function unwatch(row: WatchRow) {
  await toggle(row.kind, row.key)
  await load()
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

const { start: startAutoRefresh } = useAutoRefresh(load, 5000)

onMounted(() => {
  load()
  startAutoRefresh()
})
</script>

<template>
  <div>
    <div class="page-header">
      <h2>关注</h2>
      <div style="display: flex; align-items: center; gap: 12px">
        <span class="muted">共 {{ rows.length }} 项</span>
        <el-button :loading="loading" @click="load">刷新</el-button>
      </div>
    </div>

    <el-table :data="rows" size="small" stripe>
      <el-table-column label="类型" width="90">
        <template #default="{ row }">
          <el-tag size="small" :type="row.kind === 'systemd' ? 'primary' : 'success'">
            {{ row.kind === 'systemd' ? '服务' : '容器' }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column label="名称" min-width="200">
        <template #default="{ row }">
          <el-link
            v-if="detailPath(row)"
            type="primary"
            @click="router.push(detailPath(row))"
          >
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
  </div>
</template>
