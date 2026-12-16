<script setup lang="ts">
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import { http } from '@/api/http'
import { useAuthStore } from '@/stores/auth'

const router = useRouter()
const auth = useAuthStore()
const newPassword = ref('')
const confirmPassword = ref('')
const loading = ref(false)

async function submit() {
  if (loading.value) return
  if (Array.from(newPassword.value).length < 8) {
    ElMessage.warning('新口令至少需要 8 个字符')
    return
  }
  if (newPassword.value !== confirmPassword.value) {
    ElMessage.warning('两次输入的新口令不一致')
    return
  }

  loading.value = true
  try {
    await http.post('/api/account/password', {
      new_password: newPassword.value,
    })
    auth.reset()
    ElMessage.success('口令已修改，请使用新口令重新登录')
    await router.replace('/login')
  } catch {
    // 请求错误由全局拦截器提示。
  } finally {
    loading.value = false
  }
}
</script>

<template>
  <div class="settings-page">
    <div class="settings-content">
      <div class="page-header">
        <div>
          <h2>配置</h2>
        </div>
      </div>

      <el-card class="settings-card">
        <div class="settings-body">
          <div class="settings-title">修改管理员口令</div>
          <p class="muted settings-hint">修改成功后，所有已登录会话都会退出。</p>
          <el-form label-position="top" @submit.prevent="submit">
            <el-form-item label="新口令">
              <el-input
                v-model="newPassword"
                type="password"
                show-password
                autocomplete="new-password"
                placeholder="至少 8 个字符"
              />
            </el-form-item>
            <el-form-item label="确认新口令">
              <el-input
                v-model="confirmPassword"
                type="password"
                show-password
                autocomplete="new-password"
                placeholder="再次输入新口令"
                @keyup.enter="submit"
              />
            </el-form-item>
            <el-button type="primary" :loading="loading" @click="submit">保存口令</el-button>
          </el-form>
        </div>
      </el-card>
    </div>
  </div>
</template>

<style scoped>
.settings-page {
  width: 100%;
  min-height: 100%;
}

.settings-content {
  width: 100%;
}

.settings-card {
  width: 100%;
}

.settings-body {
  max-width: 560px;
  margin: 0 auto;
}

.settings-title {
  margin-bottom: 18px;
  font-weight: 600;
}

.settings-hint {
  margin: 0 0 18px;
}
</style>
