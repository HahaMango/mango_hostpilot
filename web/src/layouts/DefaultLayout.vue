<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { http } from '@/api/http'
import { useAuthStore } from '@/stores/auth'
import { useAutoRefresh } from '@/composables/useAutoRefresh'

const auth = useAuthStore()
const router = useRouter()
const hostname = ref('')
const dockerAvailable = ref(true)

async function loadInfo() {
  try {
    const { data } = await http.get('/api/system/info', { silent: true })
    hostname.value = data.hostname
    dockerAvailable.value = Boolean(data.docker?.available)
  } catch {
    hostname.value = ''
  }
}

const { enabled: autoRefresh, start: startAutoRefresh } = useAutoRefresh(loadInfo, 5000)

onMounted(() => {
  loadInfo()
  startAutoRefresh()
})

async function logout() {
  await auth.logout()
  router.push('/login')
}
</script>

<template>
  <el-container style="height: 100%">
    <el-aside width="200px" style="background: #1f2d3d">
      <div class="brand">HostPilot</div>
      <el-menu
        :default-active="$route.path"
        router
        background-color="#1f2d3d"
        text-color="#c0c4cc"
        active-text-color="#409eff"
      >
        <el-menu-item index="/">概览</el-menu-item>
        <el-menu-item index="/services">Systemd</el-menu-item>
        <el-sub-menu index="docker" :disabled="!dockerAvailable">
          <template #title>Docker</template>
          <el-menu-item index="/containers">容器</el-menu-item>
          <el-menu-item index="/images">镜像</el-menu-item>
          <el-menu-item index="/networks">网络与卷</el-menu-item>
        </el-sub-menu>
        <el-menu-item index="/processes">进程信息</el-menu-item>
        <el-menu-item index="/ports">端口信息</el-menu-item>
      </el-menu>
    </el-aside>
    <el-container>
      <el-header
        style="
          background: #fff;
          border-bottom: 1px solid #e4e7ed;
          display: flex;
          align-items: center;
          justify-content: flex-end;
          gap: 16px;
        "
      >
        <el-switch v-model="autoRefresh" active-text="自动刷新" />
        <span class="muted">{{ hostname }}</span>
        <el-dropdown>
          <span style="cursor: pointer">{{ auth.username }}</span>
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
.brand {
  height: 60px;
  display: flex;
  align-items: center;
  justify-content: center;
  color: #fff;
  font-size: 18px;
  font-weight: 600;
  letter-spacing: 1px;
}
</style>
