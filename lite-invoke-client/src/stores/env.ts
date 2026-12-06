import { defineStore } from 'pinia'
import { invoke } from '@tauri-apps/api/core'
import { computed, ref } from 'vue'
import type { KvRow } from '../types'

export interface EnvItem {
  id: string
  name: string
  vars: KvRow[]
}

export const ENV_KEY = 'ui.environments'
export const ENV_ACTIVE_KEY = 'ui.activeEnvId'

export const useEnvStore = defineStore('env', () => {
  const items = ref<EnvItem[]>([])
  const activeId = ref<string | null>(null)

  async function load() {
    const raw = await invoke<string | null>('settings_get', { key: ENV_KEY })
    try {
      items.value = raw ? (JSON.parse(raw) as EnvItem[]) : []
    } catch {
      items.value = []
    }
    const aid = await invoke<string | null>('settings_get', { key: ENV_ACTIVE_KEY })
    activeId.value = aid && items.value.some(e => e.id === aid) ? aid : null
  }

  async function persist() {
    await invoke('settings_set', { key: ENV_KEY, value: JSON.stringify(items.value) })
  }

  async function setActive(id: string | null) {
    activeId.value = id
    await invoke('settings_set', { key: ENV_ACTIVE_KEY, value: id ?? '' })
  }

  async function upsert(env: EnvItem) {
    const idx = items.value.findIndex(e => e.id === env.id)
    if (idx >= 0) items.value[idx] = env
    else items.value.push(env)
    await persist()
  }

  async function remove(id: string) {
    items.value = items.value.filter(e => e.id !== id)
    if (activeId.value === id) await setActive(null)
    await persist()
  }

  /** 当前激活环境的变量（enabled 且 key 非空） */
  const activeVars = computed(() => {
    const e = items.value.find(x => x.id === activeId.value)
    return (e?.vars ?? [])
      .filter(v => v.enabled && v.key.trim())
      .map(v => ({ key: v.key.trim(), value: v.value }))
  })

  return { items, activeId, load, setActive, upsert, remove, activeVars }
})

/** {{key}} 替换：返回替换结果与未命中 key 列表（未命中保持原文） */
export function substitute(
  text: string,
  vars: { key: string; value: string }[],
): { text: string; missing: string[] } {
  if (!vars.length) return { text, missing: [] }
  const map = new Map(vars.map(v => [v.key, v.value]))
  const missing = new Set<string>()
  const out = text.replace(/\{\{\s*([\w.-]+)\s*\}\}/g, (m, k: string) => {
    const v = map.get(k)
    if (v === undefined) {
      missing.add(k)
      return m
    }
    return v
  })
  return { text: out, missing: Array.from(missing) }
}
