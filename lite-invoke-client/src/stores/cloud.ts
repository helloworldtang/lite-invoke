import { defineStore } from 'pinia'
import { invoke } from '@tauri-apps/api/core'
import { ref } from 'vue'
import { useTreeStore } from './tree'

export interface CloudSessionInfo {
  username: string
  sub: string
  authBase: string
  obtainedAt: number
}

export const DEFAULT_AUTH_BASE = 'https://auth.ai-as.cc'
export const DEFAULT_CLIENT_ID = 'client_d87eba22'
export const DEFAULT_SYNC_BASE = 'https://liteinvoke.ai-as.cc'

export interface CloudCollectionBrief {
  id: string
  name: string
  updatedAt: number
}

export const useCloudStore = defineStore('cloud', () => {
  const session = ref<CloudSessionInfo | null>(null)
  const loaded = ref(false)

  async function loadSession() {
    try {
      session.value = await invoke<CloudSessionInfo | null>('cloud_session_get')
    } catch {
      session.value = null
    }
    loaded.value = true
  }

  async function login(
    authBase: string,
    clientId: string,
    username: string,
    password: string,
  ): Promise<void> {
    const s = await invoke<CloudSessionInfo>('cloud_login', {
      authBase,
      clientId,
      username,
      password,
    })
    session.value = s
  }

  async function logout(): Promise<void> {
    await invoke('cloud_logout')
    session.value = null
  }

  /** 上传本地集合到云端 */
  async function pushCollection(collectionId: string): Promise<void> {
    await invoke('sync_push', { collectionId })
  }

  /** 云端集合列表 */
  async function cloudCollections(): Promise<CloudCollectionBrief[]> {
    const v = await invoke<CloudCollectionBrief[] | { error: string }>('sync_list')
    return Array.isArray(v) ? v : []
  }

  /**
   * 拉取云端集合。本地已存在同 id 时返回 conflict=true（由调用方确认后 overwrite 重试）
   */
  async function pullCollection(
    collectionId: string,
    overwrite = false,
  ): Promise<{ conflict: boolean }> {
    const payload = await invoke<Record<string, unknown>>('sync_fetch', {
      collectionId,
    })
    const v = await invoke<{ conflict?: boolean; id?: string }>('sync_apply', {
      payload,
      overwrite,
    })
    if (v?.conflict) return { conflict: true }
    // tree 已被 App/侧栏等静态引入，这里的动态 import 拆不出独立块，只会报 ineffective dynamic import
    await useTreeStore().load()
    return { conflict: false }
  }

  return { session, loaded, loadSession, login, logout, pushCollection, cloudCollections, pullCollection }
})
