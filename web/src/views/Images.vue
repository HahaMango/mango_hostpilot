<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { http } from '@/api/http'
import { openPullStream, type LogStreamHandle } from '@/composables/useEventStream'

interface Image {
  id: string
  tags: string[]
  size: number
  created: number
}

const images = ref<Image[]>([])
const loading = ref(false)
const pullName = ref('')
const pulling = ref(false)
const progress = ref<{ status?: string; id?: string }[]>([])
let handle: LogStreamHandle | null = null

async function load() {
  loading.value = true
  try {
    const { data } = await http.get('/api/docker/images')
    images.value = data.images
  } finally {
    loading.value = false
  }
}

function formatSize(size: number) {
  if (!size) return '-'
  const units = ['B', 'KB', 'MB', 'GB']
  let value = size
  let index = 0
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024
    index += 1
  }
  return `${value.toFixed(1)} ${units[index]}`
}

function pull() {
  const image = pullName.value.trim()
  if (!image || pulling.value) return
  progress.value = []
  pulling.value = true
  handle = openPullStream(
    image,
    (item) => {
      progress.value.push(item)
      if (progress.value.length > 200) progress.value.splice(0, progress.value.length - 200)
    },
    (message) => {
      ElMessage.error(message)
      pulling.value = false
    },
    () => {
      ElMessage.success('拉取完成')
      pulling.value = false
      load()
    },
  )
}

async function remove(image: Image) {
  const label = image.tags[0] ?? image.id.slice(0, 19)
  await ElMessageBox.confirm(`确定删除镜像 ${label}？`, '删除镜像', { type: 'warning' })
  await http.delete(`/api/docker/images/${encodeURIComponent(image.id)}`)
  ElMessage.success('已删除')
  await load()
}

onMounted(load)
onBeforeUnmount(() => handle?.close())
</script>

<template>
  <div>
    <div class="page-header">
      <h2>镜像</h2>
      <el-button :loading="loading" @click="load">刷新</el-button>
    </div>

    <div class="toolbar">
      <el-input
        v-model="pullName"
        placeholder="镜像名，如 nginx:latest"
        style="width: 280px"
        @keyup.enter="pull"
      />
      <el-button type="primary" :loading="pulling" @click="pull">拉取镜像</el-button>
    </div>

    <el-card v-if="pulling || progress.length" style="margin-bottom: 16px" header="拉取进度">
      <div class="mono" style="max-height: 200px; overflow: auto">
        <div v-for="(item, index) in progress" :key="index">
          {{ item.id ? `[${item.id}] ` : '' }}{{ item.status }}
        </div>
      </div>
    </el-card>

    <el-table :data="images" v-loading="loading" stripe class="list-table">
      <el-table-column label="标签" min-width="240">
        <template #default="{ row }">
          <el-tag v-for="tag in row.tags" :key="tag" size="small" style="margin-right: 6px">
            {{ tag }}
          </el-tag>
          <span v-if="!row.tags?.length" class="muted">无标签</span>
        </template>
      </el-table-column>
      <el-table-column label="ID" min-width="180">
        <template #default="{ row }">
          <span class="mono">{{ row.id.replace('sha256:', '').slice(0, 12) }}</span>
        </template>
      </el-table-column>
      <el-table-column label="大小" width="110">
        <template #default="{ row }">{{ formatSize(row.size) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="110">
        <template #default="{ row }">
          <el-button size="small" type="danger" @click="remove(row)">删除</el-button>
        </template>
      </el-table-column>
    </el-table>
  </div>
</template>
