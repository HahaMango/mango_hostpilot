<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { Star, StarFilled } from '@element-plus/icons-vue'
import { http } from '@/api/http'
import { useWatchlist } from '@/composables/useWatchlist'

interface Port {
  private_port: number
  public_port?: number
  ip?: string
  type?: string
}

interface Container {
  id: string
  names: string[]
  image: string
  state: string
  status: string
  ports: Port[]
  created: number
}

const router = useRouter()
const { isWatched, loadWatched, toggle } = useWatchlist()
const containers = ref<Container[]>([])
const loading = ref(false)
const keyword = ref('')
const includeAll = ref(true)
const busy = ref('')

async function load() {
  loading.value = true
  try {
    const { data } = await http.get('/api/docker/containers', {
      params: { all: includeAll.value, q: keyword.value || undefined },
    })
    containers.value = data.containers
  } finally {
    loading.value = false
  }
}

async function runAction(container: Container, action: string) {
  busy.value = `${container.id}-${action}`
  try {
    await http.post(`/api/docker/containers/${container.id}/${action}`)
    ElMessage.success('操作成功')
    await load()
  } finally {
    busy.value = ''
  }
}

async function remove(container: Container) {
  await ElMessageBox.confirm(
    `确定删除容器 ${container.names[0] ?? container.id.slice(0, 12)}？`,
    '删除容器',
    { type: 'warning' },
  )
  await http.delete(`/api/docker/containers/${container.id}`, { params: { force: true } })
  ElMessage.success('已删除')
  await load()
}

function containerName(row: Container) {
  return (row.names[0] ?? row.id.slice(0, 12)).replace(/^\//, '')
}

function tagType(state: string) {
  if (state === 'running') return 'success'
  if (state === 'paused') return 'warning'
  return 'info'
}

function portText(ports: Port[]) {
  return (ports ?? [])
    .map((port) =>
      port.public_port
        ? `${port.ip ?? '0.0.0.0'}:${port.public_port}->${port.private_port}/${port.type ?? 'tcp'}`
        : `${port.private_port}/${port.type ?? 'tcp'}`,
    )
    .join(', ')
}

onMounted(() => {
  load()
  loadWatched()
})
</script>

<template>
  <div>
    <div class="page-header">
      <h2>容器</h2>
      <el-button :loading="loading" @click="load">刷新</el-button>
    </div>

    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="按名称或镜像过滤"
        style="width: 240px"
        clearable
        @keyup.enter="load"
        @clear="load"
      />
      <el-checkbox v-model="includeAll" @change="load">包含已停止</el-checkbox>
      <el-button type="primary" @click="load">查询</el-button>
    </div>

    <el-table :data="containers" v-loading="loading" stripe class="list-table">
      <el-table-column label="关注" width="70" align="center">
        <template #default="{ row }">
          <el-button
            link
            :type="isWatched('docker', containerName(row)) ? 'warning' : 'info'"
            @click="toggle('docker', containerName(row))"
          >
            <el-icon :size="16">
              <StarFilled v-if="isWatched('docker', containerName(row))" />
              <Star v-else />
            </el-icon>
          </el-button>
        </template>
      </el-table-column>
      <el-table-column label="名称" min-width="180">
        <template #default="{ row }">
          <el-link type="primary" @click="router.push(`/containers/${row.id}`)">
            {{ (row.names[0] ?? row.id.slice(0, 12)).replace(/^\//, '') }}
          </el-link>
        </template>
      </el-table-column>
      <el-table-column prop="image" label="镜像" min-width="180" show-overflow-tooltip />
      <el-table-column label="状态" width="110">
        <template #default="{ row }">
          <el-tag :type="tagType(row.state)" size="small">{{ row.state }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column prop="status" label="状态说明" min-width="140" show-overflow-tooltip />
      <el-table-column label="端口" min-width="180" show-overflow-tooltip>
        <template #default="{ row }">{{ portText(row.ports) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="300">
        <template #default="{ row }">
          <el-button size="small" :loading="busy === `${row.id}-start`" @click="runAction(row, 'start')">
            启动
          </el-button>
          <el-button size="small" :loading="busy === `${row.id}-stop`" @click="runAction(row, 'stop')">
            停止
          </el-button>
          <el-button size="small" type="primary" :loading="busy === `${row.id}-restart`" @click="runAction(row, 'restart')">
            重启
          </el-button>
          <el-button size="small" type="danger" @click="remove(row)">删除</el-button>
        </template>
      </el-table-column>
    </el-table>
  </div>
</template>
