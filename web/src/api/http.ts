import axios from 'axios'

export const http = axios.create({ withCredentials: true })

http.interceptors.request.use((config) => {
  const csrf = sessionStorage.getItem('hp_csrf')
  if (csrf) {
    config.headers = config.headers ?? {}
    ;(config.headers as Record<string, string>)['X-CSRF-Token'] = csrf
  }
  return config
})

http.interceptors.response.use(
  (response) => response,
  (error) => {
    const status = error?.response?.status
    if (status === 401 && location.pathname !== '/login') {
      sessionStorage.removeItem('hp_csrf')
      location.href = '/login'
      return Promise.reject(error)
    }
    const message =
      error?.response?.data?.message || error?.message || '请求失败'
    ElMessage.error(message)
    return Promise.reject(error)
  },
)

export interface LoginResult {
  username: string
  csrf: string
}
