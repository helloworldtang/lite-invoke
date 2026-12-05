<script setup lang="ts">
import { getVersion } from '@tauri-apps/api/app'
import { computed, onMounted, ref } from 'vue'
import { useCloudStore } from '../stores/cloud'
import { useStatsStore } from '../stores/stats'
import { useTabsStore } from '../stores/tabs'

const cloud = useCloudStore()
const stats = useStatsStore()
const tabs = useTabsStore()

const version = ref('')
onMounted(async () => {
  void cloud.loadSession()
  try {
    version.value = await getVersion()
  } catch {
    version.value = 'dev'
  }
})

/** SSE 活动连接数（opening/connected 均算挂着） */
const activeStreams = computed(
  () => Object.values(tabs.sseMap).filter(s => s.opening || s.connected).length,
)
</script>

<template>
  <footer class="status-bar">
    <span class="st-local" title="LiteInvoke 本地优先：数据仅存本机，不上传任何内容">数据存本机</span>
    <span class="st-sep" aria-hidden="true" />
    <span
      v-if="cloud.session"
      class="st-item"
      title="已登录：集合可手动上传 / 拉取同步（设置 → 云端）"
    >
      已登录 · {{ cloud.session.username }}
    </span>
    <span v-else class="st-item st-dim" title="登录后可手动上传 / 拉取集合同步（设置 → 云端）">
      未登录
    </span>
    <span class="st-flex" />
    <span v-if="activeStreams > 0" class="st-stream" title="SSE 活动连接数">SSE × {{ activeStreams }}</span>
    <span v-if="stats.sent > 0" class="st-item" title="本会话发送统计（网络级失败计入失败）">
      本会话 {{ stats.sent }} 次请求<template v-if="stats.failed > 0"> · {{ stats.failed }} 失败</template>
    </span>
    <span v-if="version" class="st-dim">v{{ version }}</span>
  </footer>
</template>
