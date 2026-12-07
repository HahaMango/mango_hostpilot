import { defineStore } from 'pinia'
import { http } from '@/api/http'

const CSRF_KEY = 'hp_csrf'

export const useAuthStore = defineStore('auth', {
  state: () => ({
    username: '' as string,
    csrf: sessionStorage.getItem(CSRF_KEY) ?? '',
    loaded: false,
  }),
  getters: {
    loggedIn: (state) => Boolean(state.username),
  },
  actions: {
    async login(username: string, password: string) {
      const { data } = await http.post('/api/login', { username, password })
      this.username = data.username
      this.csrf = data.csrf
      sessionStorage.setItem(CSRF_KEY, data.csrf)
      this.loaded = true
    },
    async fetchSession() {
      if (this.loaded) return
      try {
        const { data } = await http.get('/api/session')
        this.username = data.username
        this.csrf = data.csrf
        sessionStorage.setItem(CSRF_KEY, data.csrf)
      } catch {
        this.reset()
      } finally {
        this.loaded = true
      }
    },
    async logout() {
      try {
        await http.post('/api/logout')
      } finally {
        this.reset()
      }
    },
    reset() {
      this.username = ''
      this.csrf = ''
      sessionStorage.removeItem(CSRF_KEY)
    },
  },
})
