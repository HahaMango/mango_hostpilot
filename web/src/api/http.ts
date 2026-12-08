import axios from 'axios'

declare module 'axios' {
  export interface AxiosRequestConfig {
    // 为 true 时失败不弹全局错误提示，由调用方自行处理
    silent?: boolean
  }
}

export const http = axios.create({ withCredentials: true, timeout: 15000 })

http.interceptors.request.use((config) => {
  const csrf = sessionStorage.getItem('hp_csrf')
  if (csrf) {
    config.headers = config.headers ?? {}
    ;(config.headers as Record<string, string>)['X-CSRF-Token'] = csrf
  }
  return config
})

function errorMessage(error: {
  code?: string
  message?: string
  response?: { data?: { message?: string } }
}) {
  const server = error?.response?.data?.message
  if (server) return server
  if (error?.code === 'ECONNABORTED' || error?.code === 'ETIMEDOUT') {
    return '请求超时，请稍后重试'
  }
  if (error?.code === 'ERR_NETWORK') return '无法连接后端服务'
  return error?.message || '请求失败'
}

http.interceptors.response.use(
  (response) => response,
  (error) => {
    const status = error?.response?.status
    if (status === 401 && location.pathname !== '/login') {
      sessionStorage.removeItem('hp_csrf')
      location.href = '/login'
      return Promise.reject(error)
    }
    if (error?.config?.silent) {
      return Promise.reject(error)
    }
    ElMessage({ message: errorMessage(error), type: 'error', grouping: true })
    return Promise.reject(error)
  },
)

export interface LoginResult {
  username: string
  csrf: string
}
