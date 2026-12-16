<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { http } from '@/api/http'

interface NginxConfigResponse {
  path: string
  content: string
}

const router = useRouter()
const path = ref('')
const content = ref('')
const savedContent = ref('')
const loading = ref(true)
const saving = ref(false)
const reloading = ref(false)
const loadError = ref('')

function requestError(error: unknown) {
  const data = (error as {
    response?: { data?: { message?: string; detail?: string } }
  })?.response?.data
  return [data?.message, data?.detail].filter(Boolean).join('：') || '请求失败，请稍后重试'
}

async function loadConfig() {
  loading.value = true
  loadError.value = ''
  try {
    const { data } = await http.get<NginxConfigResponse>('/api/nginx/config', { silent: true })
    path.value = data.path
    content.value = data.content
    savedContent.value = data.content
  } catch (error) {
    loadError.value = requestError(error)
  } finally {
    loading.value = false
  }
}

async function saveConfig() {
  if (saving.value || content.value === savedContent.value) return
  saving.value = true
  try {
    await http.put('/api/nginx/config', { content: content.value }, { silent: true })
    savedContent.value = content.value
    ElMessage.success('Nginx 配置已保存；如需生效，请手动 reload')
  } catch (error) {
    ElMessage.error(requestError(error))
  } finally {
    saving.value = false
  }
}

async function reloadNginx() {
  if (reloading.value || saving.value || content.value !== savedContent.value) return
  reloading.value = true
  try {
    await http.post('/api/nginx/reload', undefined, { silent: true })
    ElMessage.success('Nginx reload 成功')
  } catch (error) {
    ElMessage.error(requestError(error))
  } finally {
    reloading.value = false
  }
}

onMounted(loadConfig)
</script>

<template>
  <div class="nginx-page">
    <div class="page-header">
      <div>
        <h2>Nginx 配置</h2>
        <p class="muted">编辑当前主配置文件；保存后需手动 reload 才会生效。</p>
      </div>
      <div class="actions">
        <el-button :disabled="loading || saving || content === savedContent" :loading="saving" @click="saveConfig">
          保存
        </el-button>
        <el-button
          type="primary"
          :disabled="loading || saving || reloading || content !== savedContent"
          :loading="reloading"
          @click="reloadNginx"
        >
          Reload
        </el-button>
      </div>
    </div>

    <el-card class="config-card">
      <div v-if="path" class="config-path">
        <span class="muted">配置文件</span>
        <code>{{ path }}</code>
      </div>
      <el-skeleton v-if="loading" :rows="12" animated />
      <el-empty v-else-if="loadError" :description="loadError">
        <el-button type="primary" @click="router.push('/settings')">修改配置文件路径</el-button>
      </el-empty>
      <div v-else class="config-editor-frame">
        <el-input
          v-model="content"
          class="config-editor"
          type="textarea"
          spellcheck="false"
          aria-label="Nginx 配置文件内容"
        />
      </div>
    </el-card>
  </div>
</template>

<style scoped>
.nginx-page {
  width: 100%;
}

.page-header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 20px;
  margin-bottom: 20px;
}

.page-header h2 {
  margin: 0;
  color: #27272a;
  font-size: 22px;
}

.page-header p {
  margin: 8px 0 0;
}

.actions {
  display: flex;
  gap: 8px;
}

.config-card {
  width: 100%;
}

.config-path {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 14px;
  overflow-wrap: anywhere;
}

.config-editor-frame {
  overflow: hidden;
  border: 1px solid #ebe8e2;
  border-radius: 10px;
  background: #fff;
  transition: border-color 0.2s, box-shadow 0.2s;
}

.config-editor-frame:focus-within {
  border-color: #5b5bd6;
  box-shadow: 0 0 0 1px #5b5bd6;
}

.config-editor :deep(.el-textarea__inner) {
  box-sizing: border-box;
  height: calc(100dvh - 300px);
  min-height: 120px;
  border: 0;
  border-radius: 0;
  box-shadow: none;
  font-family: var(--el-font-family-monospace, monospace);
  line-height: 1.55;
  scrollbar-gutter: stable;
  tab-size: 4;
}

.config-editor :deep(.el-textarea__inner:hover),
.config-editor :deep(.el-textarea__inner:focus) {
  box-shadow: none;
}

@media (max-width: 640px) {
  .page-header {
    flex-direction: column;
  }

  .config-editor :deep(.el-textarea__inner) {
    height: calc(100dvh - 360px);
  }
}
</style>
