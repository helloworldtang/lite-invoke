import { defineStore } from 'pinia'
import { invoke } from '@tauri-apps/api/core'
import { ref } from 'vue'

const KEY_SKIP_DISCARD = 'ui.skipDiscardConfirm'

/** 界面偏好（settings 表键值，App 启动时 load；后端不可用时按默认值） */
export const usePrefsStore = defineStore('prefs', () => {
  const skipDiscardConfirm = ref(false)

  async function load() {
    try {
      skipDiscardConfirm.value =
        (await invoke<string | null>('settings_get', { key: KEY_SKIP_DISCARD })) === '1'
    } catch {
      skipDiscardConfirm.value = false
    }
  }

  async function setSkipDiscardConfirm(v: boolean) {
    skipDiscardConfirm.value = v
    await invoke('settings_set', { key: KEY_SKIP_DISCARD, value: v ? '1' : '0' })
  }

  return { skipDiscardConfirm, load, setSkipDiscardConfirm }
})
