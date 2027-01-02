<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { http } from '@/api/http'

interface Image {
  id: string
  tags: string[]
  size: number
  created: number
}

const images = ref<Image[]>([])
const loading = ref(false)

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

async function remove(image: Image) {
  const label = image.tags[0] ?? image.id.slice(0, 19)
  await ElMessageBox.confirm(`确定删除镜像 ${label}？`, '删除镜像', { type: 'warning' })
  await http.delete(`/api/docker/images/${encodeURIComponent(image.id)}`)
  ElMessage.success('已删除')
  await load()
}

onMounted(load)
</script>

<template>
  <div>
    <div class="page-header">
      <h2>镜像</h2>
    </div>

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
