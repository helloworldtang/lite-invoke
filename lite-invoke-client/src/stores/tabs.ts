import { Channel } from '@tauri-apps/api/core'
import { defineStore } from 'pinia'
import { invoke } from '@tauri-apps/api/core'
import { computed, ref } from 'vue'
import { uiMessage } from '../composables/ui'
import {
  buildGrpcSpec,
  buildSendSpec,
  defaultConfig,
  settingsOf,
  type CredentialConfig,
  type GrpcResultDto,
  type GrpcServiceInfo,
  type GrpcState,
  type RequestConfig,
  type RequestRecord,
  type RequestType,
  type ResponseDto,
  type SseEvent,
  type SseState,
} from '../types'
import { substitute, useEnvStore } from './env'
import { useStatsStore } from './stats'
import { useTreeStore } from './tree'

export interface Tab {
  requestId: string
  saved: RequestRecord
  draftName: string
  draftConfig: RequestConfig
  draftType: RequestType
  /** 凭证源配置；null = 非凭证源 */
  draftCred: CredentialConfig | null
}

export interface ResponseState {
  loading: boolean
  dto: ResponseDto | null
}

const WORKSPACE_KEY = 'ui.workspace'

/** 环境变量 {{key}} 替换：作用于 URL/参数/Header/Body 原文；未命中 key 汇总提示一次 */
function applyEnvSubstitution(spec: ReturnType<typeof buildSendSpec>): void {
  const vars = useEnvStore().activeVars
  if (!vars.length) return
  const missing = new Set<string>()
  const rep = (s: string): string => {
    const r = substitute(s, vars)
    for (const m of r.missing) missing.add(m)
    return r.text
  }
  spec.url = rep(spec.url)
  for (const kv of spec.query) kv.value = rep(kv.value)
  for (const kv of spec.headers) {
    kv.key = rep(kv.key)
    kv.value = rep(kv.value)
  }
  for (const kv of spec.body.urlencoded) kv.value = rep(kv.value)
  if (spec.body.raw) spec.body.raw = rep(spec.body.raw)
  if (missing.size) {
    try {
      uiMessage().warning(`未解析的环境变量：${Array.from(missing).join('、')}（已按原文发送）`)
    } catch {
      /* message api 未初始化时静默 */
    }
  }
}

export const useTabsStore = defineStore('tabs', () => {
  const tabs = ref<Tab[]>([])
  const activeId = ref<string | null>(null)
  const stats = useStatsStore()

  const active = computed(() => tabs.value.find(t => t.requestId === activeId.value) ?? null)

  /** 显式保存模型：草稿与已保存快照不一致即脏 */
  /** 差异比较前归一化：剔除全空 KV 行——UI 始终保留一行空行供输入（Postman 式），空行不算修改。
   * 用 JSON 往返脱 reactive：structuredClone 克隆不了 Vue 的 proxy（DataCloneError 会砸掉整个渲染周期） */
  function normalizeConfig(cfg: RequestConfig): unknown {
    const cloned = JSON.parse(JSON.stringify(cfg ?? {})) as Record<string, unknown>
    const stripRows = (rows: unknown): unknown => {
      if (!Array.isArray(rows)) return rows
      return rows.filter(r => {
        const row = r as Record<string, unknown>
        return Boolean(row.key || row.value || row.description)
      })
    }
    cloned.query = stripRows(cloned.query)
    cloned.headers = stripRows(cloned.headers)
    const body = cloned.body as Record<string, unknown> | undefined
    if (body && typeof body === 'object') {
      cloned.body = { ...body, urlencoded: stripRows(body.urlencoded), formdata: stripRows(body.formdata) }
    }
    return cloned
  }

  function isDirty(t: Tab): boolean {
    return (
      t.draftName !== t.saved.name ||
      t.draftType !== t.saved.type ||
      JSON.stringify(normalizeConfig(t.draftConfig)) !== JSON.stringify(normalizeConfig(t.saved.configJson)) ||
      JSON.stringify(t.draftCred) !== JSON.stringify(t.saved.credentialJson)
    )
  }

  const dirtyCount = computed(() => tabs.value.filter(isDirty).length)

  async function open(requestId: string) {
    const existing = tabs.value.find(t => t.requestId === requestId)
    if (existing) {
      activeId.value = requestId
      persist()
      return
    }
    const rec = await invoke<RequestRecord>('get_request', { id: requestId })
    tabs.value.push({
      requestId,
      saved: rec,
      draftName: rec.name,
      draftConfig: structuredClone(rec.configJson),
      draftType: rec.type,
      draftCred: (rec.credentialJson as CredentialConfig | null) ?? null,
    })
    activeId.value = requestId
    persist()
  }

  function activate(id: string) {
    activeId.value = id
    persist()
  }

  function close(id: string) {
    const idx = tabs.value.findIndex(t => t.requestId === id)
    if (idx < 0) return
    tabs.value.splice(idx, 1)
    if (activeId.value === id) {
      const next = tabs.value[idx] ?? tabs.value[idx - 1]
      activeId.value = next ? next.requestId : null
    }
    persist()
  }

  /** 「保存」= 更新已有请求（含类型切换与凭证配置） */
  async function saveActive(): Promise<void> {
    const t = active.value
    if (!t) return
    const rec = await invoke<RequestRecord>('save_request', {
      id: t.requestId,
      name: t.draftName,
      configJson: t.draftConfig,
      credentialSourceId: t.saved.credentialSourceId,
      credentialJson: t.draftCred,
      reqType: t.draftType,
    })
    t.saved = rec
    t.draftName = rec.name
    t.draftConfig = structuredClone(rec.configJson)
    t.draftType = rec.type
    t.draftCred = (rec.credentialJson as CredentialConfig | null) ?? null
    await useTreeStore().load()
    persist()
  }

  /** 「另存为」= 以当前草稿创建新请求并打开 */
  async function saveAsActive(newName: string): Promise<void> {
    const t = active.value
    if (!t) return
    const id = await invoke<string>('create_request', {
      collectionId: t.saved.collectionId,
      folderId: t.saved.folderId,
      reqType: t.draftType,
      name: newName,
      configJson: t.draftConfig,
      credentialSourceId: t.saved.credentialSourceId,
      credentialJson: t.draftCred,
    })
    await useTreeStore().load()
    await open(id)
    persist()
  }

  /** 编辑器头部切换请求类型（HTTP/SSE/gRPC）：字段重置为该类型默认 */
  function switchType(type: RequestType) {
    const t = active.value
    if (!t || t.draftType === type) return
    t.draftType = type
    t.draftConfig = defaultConfig(type)
    persist()
  }

  /** 外部（树右键）重命名已打开的请求时同步 tab 快照，避免误报脏 */
  function syncExternalRename(id: string, name: string) {
    const t = tabs.value.find(x => x.requestId === id)
    if (t) {
      t.saved = { ...t.saved, name }
      t.draftName = name
    }
  }

  /* ---------- 发送 / 响应（按 tab 内存态，不持久化） ---------- */

  const responses = ref<Record<string, ResponseState>>({})

  function responseOf(id: string): ResponseState {
    return responses.value[id] ?? { loading: false, dto: null }
  }

  async function sendActive(): Promise<void> {
    const t = active.value
    if (!t || t.draftType === 'grpc') return
    const spec = buildSendSpec(t.draftConfig)
    if (!spec.url.trim()) return
    // 集合级 Header 合并：集合头在前；同名 Key 请求级覆盖（大小写不敏感）
    const collHeaders = useTreeStore()
      .headersOf(t.saved.collectionId)
      .filter(h => h.enabled && h.key.trim())
    if (collHeaders.length) {
      const reqKeys = new Set(
        spec.headers.filter(h => h.enabled).map(h => h.key.trim().toLowerCase()),
      )
      const merged = collHeaders
        .filter(h => !reqKeys.has(h.key.trim().toLowerCase()))
        .map(h => ({ key: h.key, value: h.value, enabled: true }))
      spec.headers = [...merged, ...spec.headers]
    }
    // 环境变量 {{key}} 替换（含集合头与请求头）
    applyEnvSubstitution(spec)
    responses.value[t.requestId] = { loading: true, dto: responses.value[t.requestId]?.dto ?? null }
    // 响应可能是 text/event-stream：挂同一 SSE 通道，时间线实时逐条出（后端按 content-type 判定，普通响应不推）
    sseMap.value[t.requestId] = { connected: false, opening: false, events: [] }
    const channel = new Channel<SseEvent>()
    channel.onmessage = (msg: SseEvent) => pushSseMsg(t.requestId, msg, false)
    try {
      const dto = await invoke<ResponseDto>('send_http_request', {
        requestId: t.requestId,
        spec,
        channel,
      })
      responses.value[t.requestId] = { loading: false, dto }
      stats.recordSend(true)
    } catch (e) {
      responses.value[t.requestId] = { loading: false, dto: null }
      stats.recordSend(false)
      throw e
    } finally {
      // 取消等路径后端不发 done：统一收尾连接态（已收事件保留，时间线可看已到部分）
      const s = sseMap.value[t.requestId]
      if (s) {
        s.connected = false
        s.opening = false
      }
    }
  }

  function cancelActive(): void {
    const t = active.value
    if (t) void invoke('cancel_http_request', { requestId: t.requestId })
  }

  /* ---------- SSE 流式 ---------- */

  const sseMap = ref<Record<string, SseState>>({})

  function sseOf(id: string): SseState {
    return sseMap.value[id] ?? { connected: false, opening: false, events: [] }
  }

  /**
   * SSE 通道消息统一入栈：open → 横幅行 + 置连接态；event / error / done 各自落行。
   * SSE 请求类型与 HTTP 打到 event-stream 端点共用；countStat 区分是否计发送统计（HTTP 在 sendActive 已计）。
   */
  function pushSseMsg(id: string, msg: SseEvent, countStat: boolean): void {
    const s = sseMap.value[id]
    if (!s) return
    if (msg.type === 'open') {
      s.opening = false
      s.connected = true
      if (countStat) stats.recordSend(true)
      s.events.push({ type: 'event', data: `— ${msg.message ?? '已连接'}`, ts: Date.now() })
    } else if (msg.type === 'event') {
      s.events.push({
        type: 'event',
        event: msg.event ?? null,
        id: msg.id ?? null,
        data: msg.data ?? '',
        ts: msg.ts ?? Date.now(),
      })
      if (s.events.length > 2000) s.events.splice(0, s.events.length - 2000)
    } else if (msg.type === 'error') {
      // 连接阶段失败计一次失败；已连上后的流内错误不算新的一次发送
      if (countStat && s.opening) stats.recordSend(false)
      s.opening = false
      s.connected = false
      s.events.push({ type: 'error', data: msg.message ?? '', ts: Date.now() })
    } else if (msg.type === 'done') {
      s.opening = false
      s.connected = false
      s.doneReason = msg.message
      s.events.push({
        type: 'done',
        data: `— 连接结束（${msg.reason ?? msg.data ?? msg.message ?? ''}）`,
        ts: Date.now(),
      })
    }
  }

  async function startSseActive(): Promise<void> {
    const t = active.value
    if (!t || t.draftType !== 'sse') return
    const spec = buildSendSpec(t.draftConfig)
    if (!spec.url.trim()) return
    const channel = new Channel<SseEvent>()
    channel.onmessage = (msg: SseEvent) => pushSseMsg(t.requestId, msg, true)
    sseMap.value[t.requestId] = { connected: false, opening: true, events: [] }
    try {
      await invoke('sse_start', { requestId: t.requestId, spec, channel })
    } catch (e) {
      sseMap.value[t.requestId] = {
        connected: false,
        opening: false,
        events: [{ type: 'error', data: String(e), ts: Date.now() }],
      }
    }
  }

  function stopSseActive(): void {
    const t = active.value
    if (t) void invoke('cancel_http_request', { requestId: t.requestId })
  }

  /* ---------- 复制为 curl ---------- */

  async function copyCurlActive(): Promise<string> {
    const t = active.value
    if (!t) return ''
    return await invoke<string>('build_curl_command', { spec: buildSendSpec(t.draftConfig) })
  }

  /* ---------- gRPC（阶段 D） ---------- */

  const grpcMap = ref<Record<string, GrpcState>>({})

  function grpcOf(id: string): GrpcState {
    return grpcMap.value[id] ?? { loading: false, result: null }
  }

  async function parseGrpcServices(protoSource: string): Promise<GrpcServiceInfo[]> {
    return await invoke<GrpcServiceInfo[]>('grpc_list_services', { protoSource })
  }

  async function grpcInvokeActive(): Promise<void> {
    const t = active.value
    if (!t || t.draftType !== 'grpc') return
    const spec = buildGrpcSpec(t.draftConfig, settingsOf(t.draftConfig))
    if (!spec.endpoint.trim() || !spec.protoSource.trim() || !spec.service || !spec.method) return
    // 环境变量 {{key}} 替换（endpoint/metadata/bodyJson）
    const vars = useEnvStore().activeVars
    if (vars.length) {
      const rep = (s: string): string => substitute(s, vars).text
      spec.endpoint = rep(spec.endpoint)
      spec.bodyJson = rep(spec.bodyJson)
      for (const kv of spec.metadata) {
        kv.key = rep(kv.key)
        kv.value = rep(kv.value)
      }
    }
    grpcMap.value[t.requestId] = { loading: true, result: grpcMap.value[t.requestId]?.result ?? null }
    try {
      const result = await invoke<GrpcResultDto>('grpc_invoke', {
        requestId: t.requestId,
        spec,
      })
      grpcMap.value[t.requestId] = { loading: false, result }
      stats.recordSend(true)
    } catch (e) {
      grpcMap.value[t.requestId] = { loading: false, result: null }
      stats.recordSend(false)
      throw e
    }
  }

  let timer: ReturnType<typeof setTimeout> | undefined
  function persist() {
    if (timer) clearTimeout(timer)
    timer = setTimeout(() => {
      void flushPersist()
    }, 300)
  }

  async function flushPersist(): Promise<void> {
    const payload = JSON.stringify({
      tabIds: tabs.value.map(t => t.requestId),
      activeId: activeId.value,
    })
    await invoke('settings_set', { key: WORKSPACE_KEY, value: payload })
  }

  async function restore(): Promise<void> {
    const raw = await invoke<string | null>('settings_get', { key: WORKSPACE_KEY })
    if (!raw) return
    try {
      const ws = JSON.parse(raw) as { tabIds?: string[]; activeId?: string | null }
      for (const id of ws.tabIds ?? []) {
        try {
          await open(id)
        } catch {
          /* 请求可能已被删除，跳过 */
        }
      }
      if (ws.activeId && tabs.value.some(t => t.requestId === ws.activeId)) {
        activeId.value = ws.activeId
      }
    } catch {
      /* 损坏的 workspace 数据忽略 */
    }
  }

  return {
    tabs,
    activeId,
    active,
    dirtyCount,
    isDirty,
    responses,
    responseOf,
    sendActive,
    cancelActive,
    sseMap,
    sseOf,
    startSseActive,
    stopSseActive,
    copyCurlActive,
    grpcMap,
    grpcOf,
    parseGrpcServices,
    grpcInvokeActive,
    open,
    activate,
    close,
    saveActive,
    saveAsActive,
    switchType,
    syncExternalRename,
    persist,
    flushPersist,
    restore,
  }
})
