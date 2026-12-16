<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import { http } from '@/api/http'
import LogViewer from '@/components/LogViewer.vue'

const route = useRoute()
const id = String(route.params.id)
const detail = ref<any>(null)

async function loadDetail() {
  const { data } = await http.get(`/api/docker/containers/${id}`)
  detail.value = data
}

async function action(verb: string) {
  await http.post(`/api/docker/containers/${id}/${verb}`)
  ElMessage.success('操作成功')
  await loadDetail()
}

function stateType(state?: string) {
  if (state === 'running') return 'success'
  if (state === 'paused') return 'warning'
  return 'info'
}

async function remove() {
  await ElMessageBox.confirm('确定删除该容器？', '删除容器', { type: 'warning' })
  await http.delete(`/api/docker/containers/${id}`, { params: { force: true } })
  ElMessage.success('已删除')
}

onMounted(loadDetail)
</script>

<template>
  <div>
    <div class="page-header">
      <h2>
        容器详情
        <span v-if="detail" class="unit-name">{{ detail.name }}</span>
      </h2>
      <div>
        <el-button @click="action('start')">启动</el-button>
        <el-button @click="action('stop')">停止</el-button>
        <el-button type="primary" @click="action('restart')">重启</el-button>
        <el-button @click="action('pause')">暂停</el-button>
        <el-button @click="action('unpause')">恢复</el-button>
        <el-button type="danger" @click="remove">删除</el-button>
      </div>
    </div>

    <el-card header="摘要" style="margin-bottom: 16px" v-if="detail">
      <el-descriptions :column="2" border size="small">
        <el-descriptions-item label="ID">{{ detail.id }}</el-descriptions-item>
        <el-descriptions-item label="名称">{{ detail.name }}</el-descriptions-item>
        <el-descriptions-item label="镜像">{{ detail.image }}</el-descriptions-item>
        <el-descriptions-item label="状态">
          <el-tag size="small" :type="stateType(detail.status)">{{ detail.status }}</el-tag>
        </el-descriptions-item>
        <el-descriptions-item label="启动时间">{{ detail.started_at || '-' }}</el-descriptions-item>
        <el-descriptions-item label="重启次数">{{ detail.restart_count ?? '-' }}</el-descriptions-item>
        <el-descriptions-item label="命令">
          {{ (detail.command ?? []).join(' ') || '-' }}
        </el-descriptions-item>
        <el-descriptions-item label="端口映射">
          <span class="mono">{{ JSON.stringify(detail.ports) }}</span>
        </el-descriptions-item>
        <el-descriptions-item label="环境变量" :span="2">
          <div class="mono" style="max-height: 120px; overflow: auto">
            <div v-for="item in detail.env ?? []" :key="item">{{ item }}</div>
          </div>
        </el-descriptions-item>
        <el-descriptions-item label="挂载点" :span="2">
          <div v-for="mount in detail.mounts ?? []" :key="mount.destination" class="mono">
            {{ mount.source }} → {{ mount.destination }}
          </div>
        </el-descriptions-item>
      </el-descriptions>
    </el-card>

    <LogViewer
      v-if="detail"
      :url="`/api/docker/containers/${encodeURIComponent(detail.name.replace(/^\//, ''))}/logs`"
    />
  </div>
</template>

<style scoped>
.unit-name {
  margin-left: 10px;
  font-size: 15px;
  font-weight: 600;
  color: var(--el-color-primary);
}
</style>
