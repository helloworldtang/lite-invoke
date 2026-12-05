import { defineStore } from 'pinia'
import { ref } from 'vue'

/** 会话级发送统计（状态栏展示，不持久化；网络级失败才计入 failed） */
export const useStatsStore = defineStore('stats', () => {
  const sent = ref(0)
  const failed = ref(0)
  function recordSend(ok: boolean) {
    sent.value += 1
    if (!ok) failed.value += 1
  }
  return { sent, failed, recordSend }
})
