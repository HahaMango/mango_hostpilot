<script setup lang="ts">
import { onMounted, provide, ref } from 'vue'
import { useRouter } from 'vue-router'
import { Expand, Fold } from '@element-plus/icons-vue'
import { http } from '@/api/http'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const router = useRouter()
const hostname = ref('')
const dockerAvailable = ref(true)
const nginxAvailable = ref(false)
const acmeAvailable = ref(false)
const collapsed = ref(localStorage.getItem('sidebar-collapsed') === '1')

function toggleCollapse() {
  collapsed.value = !collapsed.value
  localStorage.setItem('sidebar-collapsed', collapsed.value ? '1' : '0')
}

async function loadInfo() {
  try {
    const { data } = await http.get('/api/system/info', { silent: true })
    hostname.value = data.hostname
    dockerAvailable.value = Boolean(data.docker?.available)
    nginxAvailable.value = Boolean(data.nginx?.available)
    acmeAvailable.value = Boolean(data.acme?.available)
  } catch {
    hostname.value = ''
  }
}

provide('refreshSystemInfo', loadInfo)

onMounted(() => {
  loadInfo()
})

async function logout() {
  await auth.logout()
  router.push('/login')
}
</script>

<template>
  <el-container style="height: 100%">
    <el-aside :width="collapsed ? '0px' : '220px'" class="aside" :class="{ hidden: collapsed }">
      <div class="brand">
        <span class="brand-mark">HP</span>
        <span v-if="!collapsed">HostPilot</span>
      </div>
      <el-menu
        :default-active="$route.path"
        :collapse="collapsed"
        router
        background-color="#ffffff"
        text-color="#52525b"
        active-text-color="#5b5bd6"
      >
        <el-menu-item index="/">概览</el-menu-item>
        <el-menu-item index="/services">Systemd</el-menu-item>
        <el-sub-menu index="docker" :disabled="!dockerAvailable">
          <template #title>Docker</template>
          <el-menu-item index="/containers">容器</el-menu-item>
          <el-menu-item index="/images">镜像</el-menu-item>
          <el-menu-item index="/networks">网络与卷</el-menu-item>
        </el-sub-menu>
        <el-sub-menu index="nginx" :disabled="!nginxAvailable">
          <template #title>Nginx</template>
          <el-menu-item index="/nginx/config">配置</el-menu-item>
        </el-sub-menu>
        <el-menu-item index="/acme" :disabled="!acmeAvailable">ACME 证书</el-menu-item>
        <el-menu-item index="/processes">进程信息</el-menu-item>
        <el-menu-item index="/ports">端口信息</el-menu-item>
        <el-menu-item index="/settings">配置</el-menu-item>
      </el-menu>
    </el-aside>
    <el-container>
      <el-header class="header">
        <el-button text circle class="collapse-btn" @click="toggleCollapse">
          <el-icon :size="18">
            <Expand v-if="collapsed" />
            <Fold v-else />
          </el-icon>
        </el-button>
        <span class="host-pill">{{ hostname }}</span>
        <el-dropdown>
          <span class="user-chip">
            <span class="avatar">{{ auth.username?.slice(0, 1)?.toUpperCase() }}</span>
            {{ auth.username }}
          </span>
          <template #dropdown>
            <el-dropdown-menu>
              <el-dropdown-item @click="logout">退出登录</el-dropdown-item>
            </el-dropdown-menu>
          </template>
        </el-dropdown>
      </el-header>
      <el-main>
        <router-view />
      </el-main>
    </el-container>
  </el-container>
</template>

<style scoped>
.aside {
  background: #ffffff;
  border-right: 1px solid #ebe8e2;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  transition: width 0.2s;
}

.aside.hidden {
  border-right: 0;
}

.brand {
  height: 64px;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 20px;
  white-space: nowrap;
  color: #27272a;
  font-size: 16px;
  font-weight: 650;
  letter-spacing: -0.2px;
}

.brand-mark {
  width: 28px;
  height: 28px;
  border-radius: 8px;
  display: grid;
  place-items: center;
  background: linear-gradient(135deg, #7c7cf0, #5b5bd6);
  color: #fff;
  font-size: 12px;
  font-weight: 700;
}

.aside :deep(.el-menu) {
  border-right: 0;
  padding: 0 10px;
}

.aside :deep(.el-menu-item),
.aside :deep(.el-sub-menu__title) {
  height: 38px;
  line-height: 38px;
  margin: 2px 0;
  border-radius: 8px;
}

.aside :deep(.el-menu-item.is-active) {
  background: #efeefc;
  font-weight: 600;
}

.header {
  background: rgba(255, 255, 255, 0.85);
  backdrop-filter: blur(8px);
  border-bottom: 1px solid #ebe8e2;
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 14px;
}

.collapse-btn {
  margin-right: auto;
  color: #52525b;
}

.host-pill {
  padding: 4px 12px;
  border-radius: 999px;
  background: #f6f5f2;
  color: #8a8780;
  font-size: 13px;
}

.user-chip {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 4px 10px 4px 4px;
  border-radius: 999px;
  cursor: pointer;
  color: #3f3f46;
  font-size: 14px;
}

.user-chip:hover {
  background: #f6f5f2;
}

.avatar {
  width: 26px;
  height: 26px;
  border-radius: 50%;
  display: grid;
  place-items: center;
  background: #efeefc;
  color: #5b5bd6;
  font-size: 12px;
  font-weight: 700;
}
</style>
