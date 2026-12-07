<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { http } from '@/api/http'

interface Unit {
  name: string
  load: string
  active: string
  sub: string
  description: string
  unit_file_state: string
}

const router = useRouter()
const units = ref<Unit[]>([])
const loading = ref(false)
const keyword = ref('')
const state = ref('')
const actLoading = ref('')

async function load() {
  loading.value = true
  try {
    const { data } = await http.get('/api/systemd/units', {
      params: { q: keyword.value || undefined, state: state.value || undefined },
    })
    units.value = data.units
  } finally {
    loading.value = false
  }
}

async function runAction(unit: Unit, action: string) {
  actLoading.value = `${unit.name}-${action}`
  try {
    await http.post(`/api/systemd/units/${encodeURIComponent(unit.name)}/${action}`)
    ElMessage.success('操作成功')
    await load()
  } finally {
    actLoading.value = ''
  }
}

async function toggleEnabled(unit: Unit, enabled: boolean) {
  const action = enabled ? 'enable' : 'disable'
  await http.post(`/api/systemd/units/${encodeURIComponent(unit.name)}/${action}`)
  ElMessage.success('已更新开机自启')
  await load()
}

function tagType(active: string) {
  if (active === 'active') return 'success'
  if (active === 'failed') return 'danger'
  return 'info'
}

onMounted(load)
</script>

<template>
  <div>
    <div class="page-header">
      <h2>服务</h2>
      <el-button :loading="loading" @click="load">刷新</el-button>
    </div>

    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="按名称或描述过滤"
        style="width: 240px"
        clearable
        @keyup.enter="load"
        @clear="load"
      />
      <el-select v-model="state" placeholder="状态" clearable style="width: 140px" @change="load">
        <el-option label="active" value="active" />
        <el-option label="inactive" value="inactive" />
        <el-option label="failed" value="failed" />
      </el-select>
      <el-button type="primary" @click="load">查询</el-button>
    </div>

    <el-table :data="units" v-loading="loading" size="small" stripe>
      <el-table-column prop="name" label="单元" min-width="220">
        <template #default="{ row }">
          <el-link type="primary" @click="router.push(`/services/${encodeURIComponent(row.name)}`)">
            {{ row.name }}
          </el-link>
        </template>
      </el-table-column>
      <el-table-column prop="description" label="描述" min-width="220" show-overflow-tooltip />
      <el-table-column label="状态" width="110">
        <template #default="{ row }">
          <el-tag :type="tagType(row.active)" size="small">{{ row.active }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column prop="sub" label="子状态" width="110" />
      <el-table-column label="开机自启" width="110">
        <template #default="{ row }">
          <el-switch
            :model-value="row.unit_file_state === 'enabled'"
            @change="(value: boolean) => toggleEnabled(row, value)"
          />
        </template>
      </el-table-column>
      <el-table-column label="操作" width="230">
        <template #default="{ row }">
          <el-button
            size="small"
            :loading="actLoading === `${row.name}-start`"
            @click="runAction(row, 'start')"
          >
            启动
          </el-button>
          <el-button
            size="small"
            :loading="actLoading === `${row.name}-stop`"
            @click="runAction(row, 'stop')"
          >
            停止
          </el-button>
          <el-button
            size="small"
            type="primary"
            :loading="actLoading === `${row.name}-restart`"
            @click="runAction(row, 'restart')"
          >
            重启
          </el-button>
        </template>
      </el-table-column>
    </el-table>
  </div>
</template>
