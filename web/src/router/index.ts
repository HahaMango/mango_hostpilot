import { createRouter, createWebHistory } from 'vue-router'
import { useAuthStore } from '@/stores/auth'

const router = createRouter({
  history: createWebHistory(),
  routes: [
    {
      path: '/login',
      name: 'login',
      component: () => import('@/views/Login.vue'),
      meta: { public: true },
    },
    {
      path: '/',
      component: () => import('@/layouts/DefaultLayout.vue'),
      children: [
        { path: '', name: 'overview', component: () => import('@/views/Overview.vue') },
        { path: 'services', name: 'services', component: () => import('@/views/Services.vue') },
        {
          path: 'services/:name',
          name: 'service-detail',
          component: () => import('@/views/ServiceDetail.vue'),
        },
        {
          path: 'containers',
          name: 'containers',
          component: () => import('@/views/Containers.vue'),
        },
        {
          path: 'containers/:id',
          name: 'container-detail',
          component: () => import('@/views/ContainerDetail.vue'),
        },
        {
          path: 'processes',
          name: 'processes',
          component: () => import('@/views/Processes.vue'),
        },
        {
          path: 'ports',
          name: 'ports',
          component: () => import('@/views/Ports.vue'),
        },
        { path: 'images', name: 'images', component: () => import('@/views/Images.vue') },
        { path: 'networks', name: 'networks', component: () => import('@/views/Networks.vue') },
        { path: 'acme', name: 'acme', component: () => import('@/views/Acme.vue') },
        { path: 'settings', name: 'settings', component: () => import('@/views/Settings.vue') },
        {
          path: 'nginx/config',
          name: 'nginx-config',
          component: () => import('@/views/NginxConfig.vue'),
        },
      ],
    },
  ],
})

router.beforeEach(async (to) => {
  if (to.meta.public) return true
  const auth = useAuthStore()
  await auth.fetchSession()
  if (!auth.loggedIn) {
    return { name: 'login', query: { redirect: to.fullPath } }
  }
  return true
})

export default router
