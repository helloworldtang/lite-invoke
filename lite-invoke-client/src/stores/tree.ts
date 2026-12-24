import { defineStore } from 'pinia'
import { invoke } from '@tauri-apps/api/core'
import { ref } from 'vue'
import { defaultConfig, type CollectionDto, type KvRow, type NodeDto, type RequestType } from '../types'

export interface NodeInfo {
  parentId: string | null
  collectionId: string
  kind: 'folder' | 'request'
  node: NodeDto
}

export interface CreateRequestOpts {
  type?: RequestType
  name?: string
  configJson?: unknown
  /** true = 跳过「选中集合」推断，直接落默认集合（双击 tab 栏空白新建走这个） */
  preferDefault?: boolean
}

export const useTreeStore = defineStore('tree', () => {
  const collections = ref<CollectionDto[]>([])
  const index = ref(new Map<string, NodeInfo>())
  const pattern = ref('')
  const loading = ref(false)
  /** 树选中节点 key：'c:<id>' | 'f:<id>' | 'r:<id>' */
  const selectedKey = ref<string | null>(null)
  /** 兜底默认集合（Rust 侧种子化时写入 settings） */
  const defaultCollectionId = ref<string | null>(null)

  function rebuild() {
    const map = new Map<string, NodeInfo>()
    const walk = (nodes: NodeDto[], parentId: string | null, collectionId: string) => {
      for (const n of nodes) {
        map.set(n.id, { parentId, collectionId, kind: n.kind, node: n })
        if (n.kind === 'folder') walk(n.children, n.id, collectionId)
      }
    }
    for (const c of collections.value) walk(c.children, null, c.id)
    index.value = map
  }

  async function load() {
    loading.value = true
    try {
      collections.value = await invoke<CollectionDto[]>('load_tree')
      rebuild()
    } finally {
      loading.value = false
    }
  }

  async function loadDefaultCollectionId() {
    defaultCollectionId.value = await invoke<string | null>('settings_get', {
      key: 'default_collection_id',
    })
  }

  /** 同层级同类节点的当前顺序（供拖拽排序计算） */
  function siblingsOf(id: string): {
    ids: string[]
    kind: 'folder' | 'request'
    collectionId: string
    parentId: string | null
  } | null {
    const info = index.value.get(id)
    if (!info) return null
    const list = info.parentId
      ? index.value.get(info.parentId)?.node.children
      : collections.value.find(c => c.id === info.collectionId)?.children
    if (!list) return null
    return {
      ids: list.filter(n => n.kind === info.kind).map(n => n.id),
      kind: info.kind,
      collectionId: info.collectionId,
      parentId: info.parentId,
    }
  }

  /** 依据树选中项推断新建目标：文件夹→其内；请求→其同级；集合→其根 */
  function inferTargetFromSelection(): { collectionId: string; folderId: string | null } | null {
    const key = selectedKey.value
    if (!key) return null
    const id = key.slice(2)
    const info = index.value.get(id)
    if (!info) return null
    if (info.kind === 'folder') return { collectionId: info.collectionId, folderId: id }
    if (info.kind === 'request') return { collectionId: info.collectionId, folderId: info.parentId }
    return { collectionId: id, folderId: null }
  }

  function inferTargetLabel(): string | null {
    const t = inferTargetFromSelection()
    if (!t) return null
    const col = collections.value.find(c => c.id === t.collectionId)?.name ?? ''
    const folder = t.folderId ? (index.value.get(t.folderId)?.node.name ?? '') : ''
    return [col, folder].filter(Boolean).join(' / ')
  }

  /**
   * 一键新建请求：优先用树选中位置，否则落到默认集合；连默认集合都没有就先建一个。
   * 无需用户先建集合。
   */
  async function createRequestSmart(opts?: CreateRequestOpts): Promise<{
    id: string
    collectionId: string
    folderId: string | null
  }> {
    const type = opts?.type ?? 'http'
    const name = opts?.name ?? '新建请求'
    const config = opts?.configJson ?? defaultConfig(type)
    let target = opts?.preferDefault ? null : inferTargetFromSelection()
    if (!target) {
      const def = defaultCollectionId.value
      const cid =
        def && collections.value.some(c => c.id === def)
          ? def
          : (collections.value[0]?.id ?? null)
      if (!cid) {
        const newId = await createCollection('默认集合')
        target = { collectionId: newId, folderId: null }
      } else {
        target = { collectionId: cid, folderId: null }
      }
    }
    const id = await createRequest({
      collectionId: target.collectionId,
      folderId: target.folderId,
      reqType: type,
      name,
      configJson: config,
    })
    return { id, collectionId: target.collectionId, folderId: target.folderId }
  }

  async function createCollection(name: string): Promise<string> {
    const id = await invoke<string>('create_collection', { name })
    await load()
    return id
  }

  async function renameCollection(id: string, name: string) {
    await invoke('rename_collection', { id, name })
    await load()
  }

  async function deleteCollection(id: string) {
    await invoke('delete_collection', { id })
    await load()
  }

  async function createFolder(collectionId: string, parentId: string | null, name: string) {
    await invoke('create_folder', { collectionId, parentId, name })
    await load()
  }

  async function renameFolder(id: string, name: string) {
    await invoke('rename_folder', { id, name })
    await load()
  }

  async function deleteFolder(id: string) {
    await invoke('delete_folder', { id })
    await load()
  }

  async function createRequest(opts: {
    collectionId: string
    folderId: string | null
    reqType: RequestType
    name: string
    configJson: unknown
    credentialSourceId?: string | null
  }): Promise<string> {
    const id = await invoke<string>('create_request', {
      collectionId: opts.collectionId,
      folderId: opts.folderId,
      reqType: opts.reqType,
      name: opts.name,
      configJson: opts.configJson,
      credentialSourceId: opts.credentialSourceId ?? null,
    })
    await load()
    return id
  }

  async function renameRequest(id: string, name: string) {
    await invoke('rename_request', { id, name })
    await load()
  }

  /** 复制请求（含配置与凭证规则），返回新请求 id */
  async function duplicateRequest(id: string): Promise<string> {
    const newId = await invoke<string>('duplicate_request', { id })
    await load()
    return newId
  }

  async function deleteRequest(id: string) {
    await invoke('delete_request', { id })
    await load()
  }

  /** 集合级请求头（KvRow[]）：发送时合并进 HTTP/SSE 请求 */
  function headersOf(collectionId: string): KvRow[] {
    const c = collections.value.find(x => x.id === collectionId)
    if (!c?.headersJson) return []
    try {
      const arr = JSON.parse(c.headersJson)
      return Array.isArray(arr) ? (arr as KvRow[]) : []
    } catch {
      return []
    }
  }

  async function saveCollectionHeaders(collectionId: string, headers: KvRow[]) {
    await invoke('save_collection_headers', {
      id: collectionId,
      headersJson: JSON.stringify(headers),
    })
    await load()
  }

  async function moveRequest(id: string, folderId: string | null, targetCollectionId?: string) {
    await invoke('move_request', {
      id,
      folderId,
      targetCollectionId: targetCollectionId ?? null,
    })
    await load()
  }

  /** 移动文件夹到另一文件夹下（null = 集合顶层）；targetCollectionId 提供时跨集合级联移动，后端防移入自身子树 */
  async function moveFolder(id: string, targetFolderId: string | null, targetCollectionId?: string) {
    await invoke('move_folder', {
      id,
      targetFolderId,
      targetCollectionId: targetCollectionId ?? null,
    })
    await load()
  }

  async function reorder(
    kind: 'folder' | 'request',
    collectionId: string,
    parentId: string | null,
    orderedIds: string[],
  ) {
    await invoke('reorder', { kind, collectionId, folderId: parentId, orderedIds })
    await load()
  }

  return {
    collections,
    index,
    pattern,
    loading,
    selectedKey,
    defaultCollectionId,
    load,
    rebuild,
    loadDefaultCollectionId,
    siblingsOf,
    inferTargetFromSelection,
    inferTargetLabel,
    createRequestSmart,
    createCollection,
    renameCollection,
    deleteCollection,
    createFolder,
    renameFolder,
    deleteFolder,
    createRequest,
    renameRequest,
    duplicateRequest,
    deleteRequest,
    moveRequest,
    moveFolder,
    headersOf,
    saveCollectionHeaders,
    reorder,
  }
})
