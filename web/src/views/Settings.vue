<script setup lang="ts">
import { inject, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { http } from '@/api/http'
import { useAuthStore } from '@/stores/auth'

interface RuntimeConfig {
  cookie_secure: boolean
  session_ttl_hours: number
  nginx_config_path: string
  acme_path: string
  acme_account_email: string
}

const router = useRouter()
const auth = useAuthStore()
const refreshSystemInfo = inject<() => Promise<void>>('refreshSystemInfo')
const newPassword = ref('')
const confirmPassword = ref('')
const loading = ref(false)
const settingsLoading = ref(true)
const settingsError = ref('')
const settingsLoaded = ref(false)
const cookieSecure = ref(false)
const savedCookieSecure = ref(false)
const cookieSaving = ref(false)
const sessionTtlHours = ref(12)
const savedSessionTtlHours = ref(12)
const ttlSaving = ref(false)
const nginxConfigPath = ref('/etc/nginx/nginx.conf')
const savedNginxConfigPath = ref('/etc/nginx/nginx.conf')
const nginxPathSaving = ref(false)
const acmePath = ref('/root/.acme.sh')
const savedAcmePath = ref('/root/.acme.sh')
const acmePathSaving = ref(false)
const acmeAccountEmail = ref('')
const savedAcmeAccountEmail = ref('')
const acmeEmailSaving = ref(false)

function requestError(error: unknown) {
  const response = (error as { response?: { data?: { message?: string } } })?.response
  return response?.data?.message || '保存失败，请稍后重试'
}

async function loadSettings() {
  settingsLoading.value = true
  try {
    const { data } = await http.get<RuntimeConfig>('/api/config')
    cookieSecure.value = data.cookie_secure
    savedCookieSecure.value = data.cookie_secure
    sessionTtlHours.value = data.session_ttl_hours
    savedSessionTtlHours.value = data.session_ttl_hours
    nginxConfigPath.value = data.nginx_config_path
    savedNginxConfigPath.value = data.nginx_config_path
    acmePath.value = data.acme_path
    savedAcmePath.value = data.acme_path
    acmeAccountEmail.value = data.acme_account_email ?? ''
    savedAcmeAccountEmail.value = data.acme_account_email ?? ''
    settingsLoaded.value = true
  } catch {
    settingsError.value = '读取配置失败，请刷新页面重试'
  } finally {
    settingsLoading.value = false
  }
}

async function saveCookieSecure() {
  if (settingsLoading.value || cookieSaving.value) return
  if (cookieSecure.value === savedCookieSecure.value) return
  cookieSaving.value = true
  try {
    const { data } = await http.patch<RuntimeConfig>(
      '/api/config',
      { cookie_secure: cookieSecure.value },
      { silent: true },
    )
    cookieSecure.value = data.cookie_secure
    savedCookieSecure.value = data.cookie_secure
    ElMessage.success('Cookie 安全设置已保存')
  } catch (error) {
    cookieSecure.value = savedCookieSecure.value
    ElMessage.error(requestError(error))
  } finally {
    cookieSaving.value = false
  }
}

async function saveSessionTtl() {
  if (settingsLoading.value || ttlSaving.value) return
  const value = Number(sessionTtlHours.value)
  if (!Number.isInteger(value) || value < 1 || value > 8760) {
    sessionTtlHours.value = savedSessionTtlHours.value
    ElMessage.warning('会话时长须为 1 到 8760 小时的整数')
    return
  }
  if (value === savedSessionTtlHours.value) return

  ttlSaving.value = true
  try {
    const { data } = await http.patch<RuntimeConfig>(
      '/api/config',
      { session_ttl_hours: value },
      { silent: true },
    )
    sessionTtlHours.value = data.session_ttl_hours
    savedSessionTtlHours.value = data.session_ttl_hours
    ElMessage.success('会话时长已保存，仅影响新登录会话')
  } catch (error) {
    sessionTtlHours.value = savedSessionTtlHours.value
    ElMessage.error(requestError(error))
  } finally {
    ttlSaving.value = false
  }
}

async function saveNginxConfigPath() {
  if (settingsLoading.value || nginxPathSaving.value) return
  if (nginxConfigPath.value === savedNginxConfigPath.value) return
  if (!nginxConfigPath.value.trim().startsWith('/')) {
    nginxConfigPath.value = savedNginxConfigPath.value
    ElMessage.warning('Nginx 配置文件路径必须是绝对路径')
    return
  }

  nginxPathSaving.value = true
  try {
    const { data } = await http.patch<RuntimeConfig>(
      '/api/config',
      { nginx_config_path: nginxConfigPath.value },
      { silent: true },
    )
    nginxConfigPath.value = data.nginx_config_path
    savedNginxConfigPath.value = data.nginx_config_path
    await refreshSystemInfo?.()
    ElMessage.success('Nginx 配置文件路径已保存')
  } catch (error) {
    nginxConfigPath.value = savedNginxConfigPath.value
    ElMessage.error(requestError(error))
  } finally {
    nginxPathSaving.value = false
  }
}

async function saveAcmePath() {
  if (settingsLoading.value || acmePathSaving.value) return
  const value = acmePath.value.trim()
  acmePath.value = value
  if (value === savedAcmePath.value) return
  if (!value.startsWith('/') || /\s/.test(value)) {
    acmePath.value = savedAcmePath.value
    ElMessage.warning('acme.sh 目录必须是不含空格的绝对路径')
    return
  }

  acmePathSaving.value = true
  try {
    const { data } = await http.patch<RuntimeConfig>(
      '/api/config',
      { acme_path: value },
      { silent: true },
    )
    acmePath.value = data.acme_path
    savedAcmePath.value = data.acme_path
    await refreshSystemInfo?.()
    ElMessage.success('acme.sh 目录已保存')
  } catch (error) {
    acmePath.value = savedAcmePath.value
    ElMessage.error(requestError(error))
  } finally {
    acmePathSaving.value = false
  }
}

async function saveAcmeAccountEmail() {
  if (settingsLoading.value || acmeEmailSaving.value) return
  const value = acmeAccountEmail.value.trim()
  acmeAccountEmail.value = value
  if (value === savedAcmeAccountEmail.value) return
  if (value && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value)) {
    acmeAccountEmail.value = savedAcmeAccountEmail.value
    ElMessage.warning('账户邮箱格式无效')
    return
  }

  acmeEmailSaving.value = true
  try {
    const { data } = await http.patch<RuntimeConfig>(
      '/api/config',
      { acme_account_email: value },
      { silent: true },
    )
    acmeAccountEmail.value = data.acme_account_email ?? ''
    savedAcmeAccountEmail.value = data.acme_account_email ?? ''
    ElMessage.success('ACME 账户邮箱已保存')
  } catch (error) {
    acmeAccountEmail.value = savedAcmeAccountEmail.value
    ElMessage.error(requestError(error))
  } finally {
    acmeEmailSaving.value = false
  }
}

onMounted(loadSettings)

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
        <div class="settings-section">
          <div class="settings-title">修改管理员口令</div>
          <el-form label-position="left" label-width="120px" @submit.prevent="submit">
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
            <div class="form-actions">
              <el-button type="primary" :loading="loading" @click="submit">保存口令</el-button>
            </div>
          </el-form>
        </div>

        <el-divider class="section-divider" />

        <div class="settings-section">
          <div class="settings-title">运行时设置</div>
          <el-skeleton v-if="settingsLoading" :rows="2" animated />
          <p v-else-if="!settingsLoaded" class="save-error">{{ settingsError }}</p>
          <div v-else class="runtime-settings">
            <div class="setting-row">
              <div>
                <div class="setting-label">Cookie Secure</div>
                <p class="muted setting-description">启用后建议通过 HTTPS 访问控制台。</p>
              </div>
              <el-switch
                v-model="cookieSecure"
                :disabled="cookieSaving"
                aria-label="Cookie Secure"
                @change="saveCookieSecure"
              />
            </div>
            <el-form label-position="left" label-width="170px">
              <el-form-item label="会话过期时间（小时）">
                <el-input
                  v-model.number="sessionTtlHours"
                  type="number"
                  min="1"
                  max="8760"
                  :disabled="ttlSaving"
                  @blur="saveSessionTtl"
                />
              </el-form-item>
              <el-form-item label="Nginx 配置文件路径">
                <el-input
                  v-model="nginxConfigPath"
                  :disabled="nginxPathSaving"
                  placeholder="/etc/nginx/nginx.conf"
                  @blur="saveNginxConfigPath"
                />
              </el-form-item>
              <el-form-item label="acme.sh 目录">
                <el-input
                  v-model="acmePath"
                  :disabled="acmePathSaving"
                  placeholder="/root/.acme.sh"
                  @blur="saveAcmePath"
                />
                <div class="muted field-hint">
                  指向 acme home 目录（需存在 account.conf 与 dnsapi 子目录）；自动续期仍由 acme.sh 自身 cron 负责。
                </div>
              </el-form-item>
              <el-form-item label="ACME 账户邮箱">
                <el-input
                  v-model="acmeAccountEmail"
                  :disabled="acmeEmailSaving"
                  placeholder="可选，留空使用 acme.sh 默认"
                  @blur="saveAcmeAccountEmail"
                />
              </el-form-item>
            </el-form>
          </div>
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

.settings-section {
  max-width: 560px;
  margin: 0 auto;
}

.section-divider {
  margin: 24px 0;
}

.settings-title {
  margin-bottom: 18px;
  font-weight: 600;
}

.form-actions {
  display: flex;
  justify-content: flex-end;
  margin-left: 120px;
}

.runtime-settings {
  display: grid;
  gap: 20px;
}

.setting-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 20px;
}

.setting-label {
  font-weight: 600;
}

.setting-description {
  margin: 6px 0 0;
  font-size: 0.875rem;
}

.save-error {
  color: var(--el-color-danger);
}

.field-hint {
  margin-top: 4px;
  font-size: 0.8125rem;
  line-height: 1.4;
}
</style>
