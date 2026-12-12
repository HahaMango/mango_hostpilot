<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { http } from '@/api/http'

interface Network {
  id: string
  name: string
  driver: string
  scope: string
  container_count: number
}

interface Volume {
  name: string
  driver: string
  mountpoint: string
  created_at?: string
}

const networks = ref<Network[]>([])
const volumes = ref<Volume[]>([])
const loading = ref(false)
const tab = ref('networks')

async function load() {
  loading.value = true
  try {
    const [networkRes, volumeRes] = await Promise.allSettled([
      http.get('/api/docker/networks'),
      http.get('/api/docker/volumes'),
    ])
    if (networkRes.status === 'fulfilled') networks.value = networkRes.value.data.networks
    if (volumeRes.status === 'fulfilled') volumes.value = volumeRes.value.data.volumes
  } finally {
    loading.value = false
  }
}

async function removeNetwork(network: Network) {
  await ElMessageBox.confirm(`确定删除网络 ${network.name}？`, '删除网络', { type: 'warning' })
  await http.delete(`/api/docker/networks/${network.id}`)
  ElMessage.success('已删除')
  await load()
}

async function removeVolume(volume: Volume) {
  await ElMessageBox.confirm(`确定删除卷 ${volume.name}？`, '删除卷', { type: 'warning' })
  await http.delete(`/api/docker/volumes/${encodeURIComponent(volume.name)}`)
  ElMessage.success('已删除')
  await load()
}

onMounted(load)
</script>

<template>
  <div>
    <div class="page-header">
      <h2>网络与卷</h2>
      <el-button :loading="loading" @click="load">刷新</el-button>
    </div>

    <el-tabs v-model="tab">
      <el-tab-pane label="网络" name="networks">
        <el-table :data="networks" v-loading="loading" stripe class="list-table">
          <el-table-column prop="name" label="名称" min-width="180" />
          <el-table-column prop="driver" label="驱动" width="120" />
          <el-table-column prop="scope" label="范围" width="120" />
          <el-table-column prop="container_count" label="容器数" width="100" />
          <el-table-column label="操作" width="110">
            <template #default="{ row }">
              <el-button size="small" type="danger" @click="removeNetwork(row)">删除</el-button>
            </template>
          </el-table-column>
        </el-table>
      </el-tab-pane>
      <el-tab-pane label="卷" name="volumes">
        <el-table :data="volumes" v-loading="loading" stripe class="list-table">
          <el-table-column prop="name" label="名称" min-width="200" />
          <el-table-column prop="driver" label="驱动" width="120" />
          <el-table-column prop="mountpoint" label="挂载点" min-width="260" show-overflow-tooltip />
          <el-table-column prop="created_at" label="创建时间" width="200" />
          <el-table-column label="操作" width="110">
            <template #default="{ row }">
              <el-button size="small" type="danger" @click="removeVolume(row)">删除</el-button>
            </template>
          </el-table-column>
        </el-table>
      </el-tab-pane>
    </el-tabs>
  </div>
</template>
