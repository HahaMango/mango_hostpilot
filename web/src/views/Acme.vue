<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { http } from '@/api/http'

interface CertInfo {
  name: string
  domain: string
  sans: string[]
  ca?: string
  dns_provider?: string
  key_type: string
  is_ecc: boolean
  created_at?: string
  next_renew_at?: string
  expires_at: string
  days_remaining: number
  status: string
  key_file?: string
  fullchain_file?: string
  cert_file?: string
  ca_file?: string
  reload_cmd?: string
}

interface ProviderField {
  env: string
  label: string
  configured: boolean
  masked?: string
}

interface DnsProvider {
  id: string
  name: string
  configured: boolean
  fields: ProviderField[]
}

interface TaskLine {
  seq: number
  text: string
}

interface TaskView {
  id: string
  kind: string
  description: string
  status: 'running' | 'succeeded' | 'failed' | 'cancelled'
  logs: TaskLine[]
  cursor: number
  exit_code?: number
  error?: string
  created_at: string
  finished_at?: string
}

interface InstallResult {
  message: string
  output: string
}

const activeTab = ref('certs')
const certs = ref<CertInfo[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const certsLoading = ref(false)

function requestError(error: unknown) {
  const data = (error as {
    response?: { data?: { message?: string; detail?: string } }
  })?.response?.data
  return [data?.message, data?.detail].filter(Boolean).join('：') || '请求失败，请稍后重试'
}

function formatDateTime(value?: string) {
  if (!value) return '-'
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return value
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`
}

function remainText(cert: CertInfo) {
  if (cert.days_remaining < 0) return `已过期 ${Math.abs(cert.days_remaining)} 天`
  if (cert.days_remaining === 0) return '今天到期'
  return `剩余 ${cert.days_remaining} 天`
}

function remainTagType(cert: CertInfo) {
  if (cert.days_remaining < 0 || cert.status === 'expired') return 'danger'
  if (cert.days_remaining <= 7) return 'danger'
  if (cert.days_remaining <= 30 || cert.status === 'expiring') return 'warning'
  return 'success'
}

function extraSans(cert: CertInfo) {
  return (cert.sans ?? []).filter((san) => san !== cert.domain)
}

async function loadCerts() {
  certsLoading.value = true
  try {
    const { data } = await http.get('/api/acme/certs', {
      params: {
        page: page.value,
        page_size: pageSize.value,
        q: keyword.value.trim() || undefined,
      },
      silent: true,
    })
    certs.value = data.items ?? []
    total.value = Number(data.total ?? 0)
  } catch (error) {
    ElMessage.error(requestError(error))
  } finally {
    certsLoading.value = false
  }
}

function searchCerts() {
  page.value = 1
  loadCerts()
}

function changePage(nextPage: number) {
  page.value = nextPage
  loadCerts()
}

function changePageSize(size: number) {
  pageSize.value = size
  page.value = 1
  loadCerts()
}

// 安装证书
const installVisible = ref(false)
const installTarget = ref<CertInfo | null>(null)
const installLoading = ref(false)
const installResult = ref<InstallResult | null>(null)
const installForm = reactive({
  key_file: '',
  fullchain_file: '',
  cert_file: '',
  ca_file: '',
})

function defaultInstallPaths(domain: string) {
  const safe = domain.replace(/^\*\./, '')
  return {
    key_file: `/etc/nginx/ssl/${safe}.key`,
    fullchain_file: `/etc/nginx/ssl/${safe}.fullchain.pem`,
    cert_file: `/etc/nginx/ssl/${safe}.cer`,
    ca_file: `/etc/nginx/ssl/${safe}.ca`,
  }
}

function openInstall(cert: CertInfo) {
  installTarget.value = cert
  const defaults = defaultInstallPaths(cert.domain)
  installForm.key_file = cert.key_file || defaults.key_file
  installForm.fullchain_file = cert.fullchain_file || defaults.fullchain_file
  installForm.cert_file = cert.cert_file || defaults.cert_file
  installForm.ca_file = cert.ca_file || defaults.ca_file
  installResult.value = null
  installVisible.value = true
}

async function submitInstall() {
  if (!installTarget.value || installLoading.value) return
  installLoading.value = true
  installResult.value = null
  try {
    const { data } = await http.post<InstallResult>(
      `/api/acme/certs/${encodeURIComponent(installTarget.value.name)}/install`,
      { ...installForm },
      { silent: true },
    )
    installResult.value = data
    ElMessage.success(data.message || '证书安装成功')
    await loadCerts()
  } catch (error) {
    ElMessage.error(requestError(error))
  } finally {
    installLoading.value = false
  }
}

// DNS provider 凭据
const providers = ref<DnsProvider[]>([])
const providerDrafts = reactive<Record<string, Record<string, string>>>({})
const providerLoading = ref(false)
const providerBusy = ref('')

async function loadProviders() {
  providerLoading.value = true
  try {
    const { data } = await http.get('/api/acme/dns/providers', { silent: true })
    providers.value = data.items ?? []
    for (const provider of providers.value) {
      if (!providerDrafts[provider.id]) {
        providerDrafts[provider.id] = Object.fromEntries(
          provider.fields.map((field) => [field.env, '']),
        )
      }
    }
  } catch (error) {
    ElMessage.error(requestError(error))
  } finally {
    providerLoading.value = false
  }
}

async function saveProvider(provider: DnsProvider) {
  if (providerBusy.value) return
  providerBusy.value = provider.id
  try {
    await http.put(
      `/api/acme/dns/providers/${provider.id}`,
      { values: providerDrafts[provider.id] ?? {} },
      { silent: true },
    )
    providerDrafts[provider.id] = Object.fromEntries(
      provider.fields.map((field) => [field.env, '']),
    )
    ElMessage.success(`${provider.name} DNS 凭据已保存`)
    await loadProviders()
  } catch (error) {
    ElMessage.error(requestError(error))
  } finally {
    providerBusy.value = ''
  }
}

async function clearProvider(provider: DnsProvider) {
  if (providerBusy.value) return
  try {
    await ElMessageBox.confirm(`确定清空 ${provider.name} 的 DNS 凭据？`, '清空凭据', {
      type: 'warning',
      confirmButtonText: '清空',
    })
  } catch {
    return
  }
  providerBusy.value = provider.id
  try {
    await http.put(
      `/api/acme/dns/providers/${provider.id}`,
      { clear: true },
      { silent: true },
    )
    providerDrafts[provider.id] = Object.fromEntries(
      provider.fields.map((field) => [field.env, '']),
    )
    ElMessage.success(`${provider.name} DNS 凭据已清空`)
    await loadProviders()
  } catch (error) {
    ElMessage.error(requestError(error))
  } finally {
    providerBusy.value = ''
  }
}

// 签发
const issueVisible = ref(false)
const issueLoading = ref(false)
const issueForm = reactive({
  domainsText: '',
  provider: '',
  key_type: 'ec-384',
  staging: false,
  withInstall: false,
  key_file: '',
  fullchain_file: '',
  cert_file: '',
  ca_file: '',
})

function parseIssueDomains() {
  return issueForm.domainsText
    .split(/[\s,]+/)
    .map((item) => item.trim())
    .filter(Boolean)
}

function fillIssuePaths() {
  if (!issueForm.withInstall) return
  const domains = parseIssueDomains()
  const defaults = defaultInstallPaths(domains[0] || 'example.com')
  issueForm.key_file ||= defaults.key_file
  issueForm.fullchain_file ||= defaults.fullchain_file
  issueForm.cert_file ||= defaults.cert_file
  issueForm.ca_file ||= defaults.ca_file
}

function openIssue() {
  issueForm.domainsText = ''
  issueForm.provider = providers.value.find((provider) => provider.configured)?.id ?? providers.value[0]?.id ?? ''
  issueForm.key_type = 'ec-384'
  issueForm.staging = false
  issueForm.withInstall = false
  issueForm.key_file = ''
  issueForm.fullchain_file = ''
  issueForm.cert_file = ''
  issueForm.ca_file = ''
  issueVisible.value = true
}

async function submitIssue() {
  if (issueLoading.value) return
  const domains = parseIssueDomains()
  if (!domains.length) {
    ElMessage.warning('请至少填写一个域名')
    return
  }
  if (!issueForm.provider) {
    ElMessage.warning('请选择 DNS provider')
    return
  }
  const payload: Record<string, unknown> = {
    domains,
    provider: issueForm.provider,
    key_type: issueForm.key_type,
    staging: issueForm.staging,
  }
  if (issueForm.withInstall) {
    payload.install = {
      key_file: issueForm.key_file,
      fullchain_file: issueForm.fullchain_file,
      cert_file: issueForm.cert_file,
      ca_file: issueForm.ca_file,
    }
  }
  issueLoading.value = true
  try {
    const { data } = await http.post('/api/acme/issue', payload, { silent: true })
    issueVisible.value = false
    await openTask(data.task_id)
  } catch (error) {
    ElMessage.error(requestError(error))
  } finally {
    issueLoading.value = false
  }
}

// 任务轮询
const taskVisible = ref(false)
const task = ref<TaskView | null>(null)
const taskId = ref('')
const taskLogs = ref<TaskLine[]>([])
const taskLogRef = ref<HTMLElement | null>(null)
let pollTimer: number | undefined

const taskStatusText: Record<string, string> = {
  running: '运行中',
  succeeded: '已成功',
  failed: '已失败',
  cancelled: '已取消',
}

function taskStatusType(status?: string) {
  if (status === 'succeeded') return 'success'
  if (status === 'failed') return 'danger'
  if (status === 'cancelled') return 'info'
  return 'warning'
}

function stopPolling() {
  if (pollTimer !== undefined) {
    window.clearTimeout(pollTimer)
    pollTimer = undefined
  }
}

async function pollTask() {
  if (!taskId.value) return
  const id = taskId.value
  const previousStatus = task.value?.status
  const since = task.value?.cursor ?? 0
  try {
    const { data } = await http.get<TaskView>(`/api/acme/tasks/${id}`, {
      params: { since },
      silent: true,
    })
    if (taskId.value !== id) return
    if (since === 0) {
      taskLogs.value = data.logs ?? []
    } else {
      taskLogs.value.push(...(data.logs ?? []))
    }
    if (taskLogs.value.length > 500) {
      taskLogs.value = taskLogs.value.slice(taskLogs.value.length - 500)
    }
    task.value = data
    await nextTick()
    if (taskLogRef.value) taskLogRef.value.scrollTop = taskLogRef.value.scrollHeight

    if (data.status === 'running') {
      const delay = document.hidden ? 5000 : 1500
      pollTimer = window.setTimeout(pollTask, delay)
      return
    }
    stopPolling()
    sessionStorage.removeItem('hp_acme_task_id')
    if (previousStatus !== data.status || previousStatus === undefined) {
      if (data.status === 'succeeded') {
        ElMessage.success('ACME 任务已完成')
        await loadCerts()
      } else if (data.status === 'failed') {
        ElMessage.error(data.error || 'ACME 任务失败')
      } else if (data.status === 'cancelled') {
        ElMessage.info('ACME 任务已取消')
      }
    }
  } catch (error) {
    if (taskId.value !== id) return
    stopPolling()
    sessionStorage.removeItem('hp_acme_task_id')
    const status = (error as { response?: { status?: number } })?.response?.status
    if (status === 404) {
      ElMessage.warning('任务不存在或已被清理')
      taskVisible.value = false
    } else {
      ElMessage.error(requestError(error))
    }
  }
}

async function openTask(id: string) {
  stopPolling()
  taskId.value = id
  task.value = null
  taskLogs.value = []
  taskVisible.value = true
  sessionStorage.setItem('hp_acme_task_id', id)
  await pollTask()
}

async function cancelTask() {
  if (!taskId.value || task.value?.status !== 'running') return
  try {
    const { data } = await http.post<TaskView>(
      `/api/acme/tasks/${taskId.value}/cancel`,
      undefined,
      { silent: true },
    )
    stopPolling()
    sessionStorage.removeItem('hp_acme_task_id')
    task.value = data
    taskLogs.value = data.logs ?? taskLogs.value
    ElMessage.info('ACME 任务已取消')
  } catch (error) {
    ElMessage.error(requestError(error))
  }
}

async function renewCert(cert: CertInfo, force: boolean) {
  try {
    if (force) {
      await ElMessageBox.confirm(
        `确定强制重签 ${cert.name}？这会立即向 CA 重新申请证书，可能触发 CA 限速。`,
        '强制重签确认',
        { type: 'warning', confirmButtonText: '强制重签' },
      )
    } else {
      await ElMessageBox.confirm(`确定为 ${cert.name} 提交续期任务？`, '续期证书', {
        type: 'info',
        confirmButtonText: '提交续期',
      })
    }
  } catch {
    return
  }
  try {
    const { data } = await http.post(
      `/api/acme/certs/${encodeURIComponent(cert.name)}/renew`,
      { force },
      { silent: true },
    )
    await openTask(data.task_id)
  } catch (error) {
    ElMessage.error(requestError(error))
  }
}

watch(
  () => issueForm.domainsText,
  () => {
    if (issueForm.withInstall && issueForm.key_file === '') fillIssuePaths()
  },
)

onMounted(async () => {
  await Promise.all([loadCerts(), loadProviders()])
  const savedTask = sessionStorage.getItem('hp_acme_task_id')
  if (savedTask) {
    openTask(savedTask)
  }
})

onBeforeUnmount(stopPolling)
</script>

<template>
  <div class="acme-page">
    <div class="page-header">
      <div>
        <h2>ACME 证书</h2>
        <p class="muted">
          acme.sh 证书查看、安装与 DNS-01 签发；自动续期由 acme.sh 自身 cron 负责，HostPilot 不托管续期调度。
        </p>
      </div>
    </div>

    <el-tabs v-model="activeTab">
      <el-tab-pane label="证书" name="certs">
        <div class="toolbar">
          <el-input
            v-model="keyword"
            placeholder="按域名、名称或 CA 搜索"
            style="width: 260px"
            clearable
            @keyup.enter="searchCerts"
            @clear="searchCerts"
          />
          <el-button @click="searchCerts">查询</el-button>
          <el-button :loading="certsLoading" @click="loadCerts">刷新</el-button>
          <div class="toolbar-spacer" />
          <el-button type="primary" @click="openIssue">签发证书</el-button>
        </div>

        <el-table :data="certs" v-loading="certsLoading" stripe class="list-table">
          <el-table-column label="域名 / SAN" min-width="220">
            <template #default="{ row }">
              <div class="domain-cell">
                <span class="domain-main">{{ row.domain }}</span>
                <div v-if="extraSans(row).length" class="muted domain-san">
                  SAN: {{ extraSans(row).join('、') }}
                </div>
                <div class="muted domain-name">{{ row.name }}</div>
              </div>
            </template>
          </el-table-column>
          <el-table-column label="CA / DNS" min-width="160">
            <template #default="{ row }">
              <div>{{ row.ca || '-' }}</div>
              <div v-if="row.dns_provider" class="muted">{{ row.dns_provider }}</div>
            </template>
          </el-table-column>
          <el-table-column label="密钥类型" width="110">
            <template #default="{ row }">
              <el-tag size="small" :type="row.is_ecc ? 'primary' : 'info'">
                {{ row.key_type }}
              </el-tag>
            </template>
          </el-table-column>
          <el-table-column label="到期时间 / 剩余" min-width="180">
            <template #default="{ row }">
              <div>{{ formatDateTime(row.expires_at) }}</div>
              <el-tag size="small" :type="remainTagType(row)" style="margin-top: 4px">
                {{ remainText(row) }}
              </el-tag>
            </template>
          </el-table-column>
          <el-table-column label="安装目标" min-width="200" show-overflow-tooltip>
            <template #default="{ row }">
              <template v-if="row.fullchain_file || row.key_file">
                <div>{{ row.fullchain_file || '-' }}</div>
                <div class="muted">{{ row.key_file || '-' }}</div>
              </template>
              <span v-else class="muted">未安装</span>
            </template>
          </el-table-column>
          <el-table-column label="创建 / 下次续期" min-width="170">
            <template #default="{ row }">
              <div>{{ formatDateTime(row.created_at) }}</div>
              <div class="muted">{{ formatDateTime(row.next_renew_at) }}</div>
            </template>
          </el-table-column>
          <el-table-column label="操作" width="220" fixed="right">
            <template #default="{ row }">
              <el-button link type="primary" @click="openInstall(row)">安装</el-button>
              <el-button link type="primary" @click="renewCert(row, false)">续期</el-button>
              <el-button link type="warning" @click="renewCert(row, true)">强制重签</el-button>
            </template>
          </el-table-column>
          <template #empty>
            <div style="padding: 24px 0">
              <div>暂无证书</div>
              <div class="muted" style="margin-top: 6px">
                可通过“签发证书”创建，或检查配置页的 acme.sh 目录是否正确
              </div>
            </div>
          </template>
        </el-table>

        <div class="pagination-row" v-if="total > 0">
          <el-pagination
            :current-page="page"
            :page-size="pageSize"
            :total="total"
            :page-sizes="[10, 20, 50, 100]"
            layout="total, sizes, prev, pager, next"
            @current-change="changePage"
            @size-change="changePageSize"
          />
        </div>
      </el-tab-pane>

      <el-tab-pane label="DNS 凭据" name="dns">
        <p class="muted dns-hint">
          凭据写入 acme.sh 的 account.conf（权限 0600），保存后不会回显完整内容；供 acme.sh 自身 cron 自动续期使用。
        </p>
        <el-skeleton v-if="providerLoading && !providers.length" :rows="6" animated />
        <div v-else class="provider-list">
          <el-card v-for="provider in providers" :key="provider.id" class="provider-card">
            <template #header>
              <div class="provider-header">
                <div class="provider-title">
                  <span>{{ provider.name }}</span>
                  <code class="provider-id">{{ provider.id }}</code>
                </div>
                <el-tag size="small" :type="provider.configured ? 'success' : 'info'">
                  {{ provider.configured ? '已配置' : '未配置' }}
                </el-tag>
              </div>
            </template>
            <div class="provider-fields">
              <el-form label-position="top">
                <el-form-item
                  v-for="field in provider.fields"
                  :key="field.env"
                  :label="`${field.label}（${field.env}）`"
                >
                  <el-input
                    v-model="providerDrafts[provider.id][field.env]"
                    type="password"
                    show-password
                    autocomplete="new-password"
                    :placeholder="
                      field.configured
                        ? `当前：${field.masked || '已配置'}（留空不修改，提交完整凭据覆盖）`
                        : '请输入凭据'
                    "
                  />
                </el-form-item>
              </el-form>
              <div class="provider-actions">
                <el-button
                  type="primary"
                  :loading="providerBusy === provider.id"
                  @click="saveProvider(provider)"
                >
                  保存凭据
                </el-button>
                <el-button
                  type="danger"
                  plain
                  :disabled="providerBusy === provider.id || !provider.configured"
                  @click="clearProvider(provider)"
                >
                  清空凭据
                </el-button>
              </div>
            </div>
          </el-card>
        </div>
      </el-tab-pane>
    </el-tabs>

    <el-dialog v-model="installVisible" title="安装证书" width="560px">
      <div v-if="installTarget" class="install-target muted">
        证书：{{ installTarget.name }}（{{ installTarget.key_type }}）
      </div>
      <el-form label-position="top">
        <el-form-item label="私钥目标路径（--key-file）">
          <el-input v-model="installForm.key_file" placeholder="/etc/nginx/ssl/example.com.key" />
        </el-form-item>
        <el-form-item label="完整证书链路径（--fullchain-file）">
          <el-input
            v-model="installForm.fullchain_file"
            placeholder="/etc/nginx/ssl/example.com.fullchain.pem"
          />
        </el-form-item>
        <el-form-item label="证书路径（--cert-file）">
          <el-input v-model="installForm.cert_file" placeholder="/etc/nginx/ssl/example.com.cer" />
        </el-form-item>
        <el-form-item label="CA 证书路径（--ca-file）">
          <el-input v-model="installForm.ca_file" placeholder="/etc/nginx/ssl/example.com.ca" />
        </el-form-item>
      </el-form>
      <div v-if="installTarget?.reload_cmd" class="existing-reload muted">
        现有 reloadcmd：<code>{{ installTarget.reload_cmd }}</code>
      </div>
      <div v-if="installResult" class="install-result">
        <el-alert :title="installResult.message" type="success" :closable="false" />
        <pre v-if="installResult.output" class="command-output">{{ installResult.output }}</pre>
      </div>
      <template #footer>
        <el-button @click="installVisible = false">关闭</el-button>
        <el-button type="primary" :loading="installLoading" @click="submitInstall">
          执行安装
        </el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="issueVisible" title="签发证书（DNS-01）" width="600px">
      <el-form label-position="top">
        <el-form-item label="域名（每行一个，支持通配符 *.example.com）">
          <el-input
            v-model="issueForm.domainsText"
            type="textarea"
            :rows="3"
            placeholder="example.com&#10;*.example.com"
            @blur="fillIssuePaths"
          />
        </el-form-item>
        <el-form-item label="DNS provider">
          <el-select v-model="issueForm.provider" placeholder="选择 DNS provider" style="width: 100%">
            <el-option
              v-for="provider in providers"
              :key="provider.id"
              :label="`${provider.name}${provider.configured ? '' : '（未配置凭据）'}`"
              :value="provider.id"
            />
          </el-select>
          <div v-if="issueForm.provider && !providers.find((p) => p.id === issueForm.provider)?.configured" class="muted field-note">
            该 provider 尚未配置凭据，请先到“DNS 凭据”页填写。
          </div>
        </el-form-item>
        <el-form-item label="密钥类型">
          <el-select v-model="issueForm.key_type" style="width: 100%">
            <el-option label="ECC 384 位（ec-384，推荐）" value="ec-384" />
            <el-option label="RSA 2048 位（2048）" value="2048" />
            <el-option label="RSA 3072 位（3072）" value="3072" />
            <el-option label="RSA 4096 位（4096）" value="4096" />
          </el-select>
        </el-form-item>
        <el-form-item>
          <el-checkbox v-model="issueForm.staging">使用 staging 测试环境</el-checkbox>
          <div class="muted field-note">测试证书不受浏览器信任，但可避免触发 Let's Encrypt 生产限速。</div>
        </el-form-item>
        <el-form-item>
          <el-checkbox v-model="issueForm.withInstall" @change="fillIssuePaths">
            签发成功后立即安装证书
          </el-checkbox>
        </el-form-item>
        <template v-if="issueForm.withInstall">
          <el-form-item label="私钥目标路径">
            <el-input v-model="issueForm.key_file" placeholder="/etc/nginx/ssl/example.com.key" />
          </el-form-item>
          <el-form-item label="完整证书链路径">
            <el-input
              v-model="issueForm.fullchain_file"
              placeholder="/etc/nginx/ssl/example.com.fullchain.pem"
            />
          </el-form-item>
          <el-form-item label="证书路径">
            <el-input v-model="issueForm.cert_file" placeholder="/etc/nginx/ssl/example.com.cer" />
          </el-form-item>
          <el-form-item label="CA 证书路径">
            <el-input v-model="issueForm.ca_file" placeholder="/etc/nginx/ssl/example.com.ca" />
          </el-form-item>
        </template>
      </el-form>
      <template #footer>
        <el-button @click="issueVisible = false">取消</el-button>
        <el-button type="primary" :loading="issueLoading" @click="submitIssue">提交签发</el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="taskVisible" title="ACME 任务" width="720px">
      <div v-if="task" class="task-summary">
        <div class="task-title">{{ task.description }}</div>
        <div class="task-meta">
          <el-tag size="small" :type="taskStatusType(task.status)">
            {{ taskStatusText[task.status] ?? task.status }}
          </el-tag>
          <span class="muted">任务 ID：{{ task.id }}</span>
          <span class="muted">开始：{{ formatDateTime(task.created_at) }}</span>
        </div>
        <el-alert
          v-if="task.error"
          :title="task.error"
          type="error"
          :closable="false"
          style="margin-top: 10px"
        />
      </div>
      <div ref="taskLogRef" class="task-logs">
        <div v-if="!taskLogs.length" class="muted">暂无日志</div>
        <div v-for="line in taskLogs" :key="line.seq" class="task-log-line">
          {{ line.text }}
        </div>
      </div>
      <div class="muted task-note">
        任务在 HostPilot 进程内运行；重启 HostPilot 会中止未完成任务，证书磁盘状态为最终事实来源。
      </div>
      <template #footer>
        <el-button @click="taskVisible = false">关闭</el-button>
        <el-button
          v-if="task?.status === 'running'"
          type="danger"
          plain
          @click="cancelTask"
        >
          取消任务
        </el-button>
      </template>
    </el-dialog>
  </div>
</template>

<style scoped>
.acme-page {
  width: 100%;
}

.page-header h2 {
  margin: 0;
  color: #27272a;
  font-size: 22px;
}

.page-header p {
  margin: 8px 0 0;
}

.toolbar {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  margin-bottom: 14px;
}

.toolbar-spacer {
  flex: 1;
}

.domain-cell {
  display: grid;
  gap: 2px;
}

.domain-main {
  font-weight: 600;
  color: #27272a;
}

.domain-san,
.domain-name {
  font-size: 0.8125rem;
  overflow-wrap: anywhere;
}

.pagination-row {
  display: flex;
  justify-content: flex-end;
  margin-top: 14px;
}

.dns-hint {
  margin: 0 0 14px;
  font-size: 0.875rem;
}

.provider-list {
  display: grid;
  gap: 14px;
}

.provider-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.provider-title {
  display: flex;
  align-items: center;
  gap: 8px;
  font-weight: 600;
}

.provider-id {
  font-size: 12px;
  color: #8a8780;
  background: #f6f5f2;
  border-radius: 6px;
  padding: 2px 6px;
}

.provider-fields {
  max-width: 560px;
}

.provider-actions {
  display: flex;
  gap: 8px;
}

.install-target {
  margin-bottom: 12px;
}

.field-note {
  margin-top: 4px;
  font-size: 0.8125rem;
  line-height: 1.4;
}

.existing-reload {
  margin-top: 8px;
  font-size: 0.8125rem;
  overflow-wrap: anywhere;
}

.install-result {
  display: grid;
  gap: 8px;
  margin-top: 12px;
}

.command-output,
.task-logs {
  margin: 0;
  padding: 10px 12px;
  border-radius: 8px;
  background: #1f1f23;
  color: #e4e4e7;
  font-family: var(--el-font-family-monospace, monospace);
  font-size: 12px;
  line-height: 1.5;
  overflow: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.command-output {
  max-height: 220px;
}

.task-logs {
  margin-top: 12px;
  height: 320px;
  max-height: 55vh;
}

.task-summary {
  display: grid;
  gap: 8px;
}

.task-title {
  font-weight: 600;
}

.task-meta {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  font-size: 0.8125rem;
}

.task-log-line {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.task-note {
  margin-top: 10px;
  font-size: 0.8125rem;
}
</style>
