<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { Star, StarFilled } from '@element-plus/icons-vue'
import { http } from '@/api/http'
import { useWatchlist } from '@/composables/useWatchlist'

interface Unit {
  name: string
  load: string
  active: string
  sub: string
  description: string
  unit_file_state: string
}

const unitTypes = [
  { label: 'service 服务', value: 'service' },
  { label: 'socket 套接字', value: 'socket' },
  { label: 'timer 定时器', value: 'timer' },
  { label: 'path 路径', value: 'path' },
  { label: 'target 目标', value: 'target' },
  { label: 'mount 挂载', value: 'mount' },
  { label: 'automount 自动挂载', value: 'automount' },
  { label: 'swap 交换分区', value: 'swap' },
  { label: 'slice 切片', value: 'slice' },
  { label: 'scope 作用域', value: 'scope' },
  { label: 'device 设备', value: 'device' },
]

const router = useRouter()
const { isWatched, loadWatched, toggle } = useWatchlist()
const units = ref<Unit[]>([])
const loading = ref(false)
const keyword = ref('')
const state = ref('active')
const unitType = ref('service')
const actLoading = ref('')

async function load() {
  loading.value = true
  try {
    const { data } = await http.get('/api/systemd/units', {
      params: {
        type: unitType.value,
        q: keyword.value || undefined,
        state: state.value,
      },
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

onMounted(() => {
  load()
  loadWatched()
})
</script>

<template>
  <div>
    <div class="page-header">
      <h2>Systemd</h2>
      <div style="display: flex; align-items: center; gap: 12px">
        <span class="muted">
          共 {{ units.length }} 个
        </span>
        <el-button :loading="loading" @click="load">刷新</el-button>
      </div>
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
      <el-select v-model="unitType" style="width: 180px" @change="load">
        <el-option v-for="item in unitTypes" :key="item.value" :label="item.label" :value="item.value" />
      </el-select>
      <el-select v-model="state" style="width: 140px" @change="load">
        <el-option label="active" value="active" />
        <el-option label="inactive" value="inactive" />
        <el-option label="failed" value="failed" />
      </el-select>
      <el-button type="primary" @click="load">查询</el-button>
    </div>

    <el-table :data="units" v-loading="loading" stripe class="list-table">
      <el-table-column label="关注" width="70" align="center">
        <template #default="{ row }">
          <el-button
            link
            :type="isWatched('systemd', row.name) ? 'warning' : 'info'"
            @click="toggle('systemd', row.name)"
          >
            <el-icon :size="16">
              <StarFilled v-if="isWatched('systemd', row.name)" />
              <Star v-else />
            </el-icon>
          </el-button>
        </template>
      </el-table-column>
      <el-table-column prop="name" label="单元" min-width="260">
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
      <template #empty>
        <span class="muted">没有匹配的单元</span>
      </template>
    </el-table>
  </div>
</template>
