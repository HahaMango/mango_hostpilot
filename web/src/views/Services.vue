<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { http } from '@/api/http'

interface Unit {
  name: string
  load: string
  active: string
  sub: string
  description: string
  unit_file_state: string
  fragment_path?: string
  origin?: string
}

const HIDE_SYSTEM_KEY = 'hostpilot.hideSystemServices'

const router = useRouter()
const units = ref<Unit[]>([])
const loading = ref(false)
const keyword = ref('')
const state = ref('')
const actLoading = ref('')
const hideSystem = ref(localStorage.getItem(HIDE_SYSTEM_KEY) !== 'false')

const visibleUnits = computed(() =>
  hideSystem.value
    ? units.value.filter((unit) => (unit.origin ?? 'local') === 'local')
    : units.value,
)
const hiddenCount = computed(() => units.value.length - visibleUnits.value.length)

const origins: Record<string, { label: string; type: 'info' | 'success' | 'warning' | 'danger' }> = {
  local: { label: '自建', type: 'success' },
  vendor: { label: '发行版', type: 'info' },
  runtime: { label: '运行时', type: 'warning' },
  none: { label: '未知', type: 'info' },
}

function originOf(unit: Unit) {
  return origins[unit.origin ?? 'local'] ?? origins.none
}

watch(hideSystem, (value) => localStorage.setItem(HIDE_SYSTEM_KEY, String(value)))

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
      <div style="display: flex; align-items: center; gap: 12px">
        <span class="muted">
          共 {{ units.length }} 个
          <template v-if="hiddenCount > 0">· 已隐藏 {{ hiddenCount }} 个</template>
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
      <el-select v-model="state" placeholder="状态" clearable style="width: 140px" @change="load">
        <el-option label="active" value="active" />
        <el-option label="inactive" value="inactive" />
        <el-option label="failed" value="failed" />
      </el-select>
      <el-switch v-model="hideSystem" active-text="隐藏系统服务" />
      <el-button type="primary" @click="load">查询</el-button>
    </div>

    <el-table :data="visibleUnits" v-loading="loading" size="small" stripe>
      <el-table-column prop="name" label="单元" min-width="260">
        <template #default="{ row }">
          <el-link type="primary" @click="router.push(`/services/${encodeURIComponent(row.name)}`)">
            {{ row.name }}
          </el-link>
          <el-tooltip
            :content="row.fragment_path || '无单元文件（not-found 或 masked）'"
            placement="top"
          >
            <el-tag :type="originOf(row).type" size="small" effect="plain" style="margin-left: 6px">
              {{ originOf(row).label }}
            </el-tag>
          </el-tooltip>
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
        <span class="muted">
          {{
            units.length > 0
              ? '当前过滤条件隐藏了全部服务，可关闭“隐藏系统服务”查看'
              : '没有匹配的服务'
          }}
        </span>
      </template>
    </el-table>
  </div>
</template>
