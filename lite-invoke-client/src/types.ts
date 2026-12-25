export type RequestType = 'http' | 'sse' | 'grpc'

export interface NodeDto {
  id: string
  kind: 'folder' | 'request'
  name: string
  reqType?: RequestType
  /** 是凭证源（credential_json 非空） */
  credSource?: boolean
  children: NodeDto[]
}

export interface CollectionDto {
  id: string
  name: string
  description: string
  /** 集合级请求头（KvRow JSON 数组字符串） */
  headersJson: string
  children: NodeDto[]
}

export interface RequestRecord {
  id: string
  collectionId: string
  folderId: string | null
  name: string
  description: string
  type: RequestType
  configJson: RequestConfig
  credentialJson: unknown
  credentialSourceId: string | null
  createdAt: number
  updatedAt: number
}

export interface KvRow {
  key: string
  value: string
  enabled: boolean
  description?: string
}

export type BodyMode = 'none' | 'raw' | 'urlencoded' | 'formdata' | 'binary'

export interface BodyConfig {
  mode: BodyMode
  raw: { lang: 'json' | 'text'; text: string }
  urlencoded: KvRow[]
  formdata: KvRow[]
  /** binary 模式：本地文件路径 */
  binary: { path: string }
}

/** 阶段 A+B：config 结构按 PRD §7 约定，gRPC 字段级编辑器在阶段 D 接入 */
export type RequestConfig = Record<string, unknown>

/** 差异比较前归一化：剔除全空 KV 行——UI 始终保留一行空行供输入，空行不算修改。
 * 用 JSON 往返脱 reactive：structuredClone 克隆不了 Vue 的 proxy（DataCloneError） */
export function normalizeRequestConfig(cfg: RequestConfig): RequestConfig {
  const cloned = JSON.parse(JSON.stringify(cfg ?? {})) as RequestConfig
  const strip = (rows: unknown): unknown =>
    Array.isArray(rows)
      ? rows.filter(r => {
          const row = r as Record<string, unknown>
          return Boolean(row.key || row.value || row.description)
        })
      : rows
  cloned.query = strip(cloned.query)
  cloned.headers = strip(cloned.headers)
  const body = cloned.body as Record<string, unknown> | undefined
  if (body && typeof body === 'object') {
    cloned.body = { ...body, urlencoded: strip(body.urlencoded), formdata: strip(body.formdata) }
  }
  return cloned
}

export function defaultConfig(type: RequestType): RequestConfig {
  if (type === 'grpc') {
    return {
      endpoint: '',
      tls: false,
      caPem: '',
      proto: { source: 'inline', content: '', reflection: false },
      service: '',
      method: '',
      metadata: [],
      bodyJson: '{}',
    }
  }
  return {
    method: 'GET',
    url: '',
    query: [],
    headers: [],
    body: {
      mode: 'none',
      raw: { lang: 'json', text: '' },
      urlencoded: [],
      formdata: [],
      binary: { path: '' },
    },
  }
}

export function kvOf(config: RequestConfig, field: 'query' | 'headers'): KvRow[] {
  const v = config[field]
  return Array.isArray(v) ? (v as KvRow[]) : []
}

export function bodyOf(config: RequestConfig): BodyConfig {
  const b = (config.body ?? {}) as Partial<BodyConfig>
  return {
    mode: b.mode ?? 'none',
    raw: b.raw ?? { lang: 'json', text: '' },
    urlencoded: b.urlencoded ?? [],
    formdata: b.formdata ?? [],
    binary: b.binary ?? { path: '' },
  }
}

/* ---------- 发送（阶段 B） ---------- */

export interface SendSpec {
  method: string
  url: string
  query: SendKv[]
  headers: SendKv[]
  body: {
    mode: BodyMode
    raw: string | null
    rawLang: 'json' | 'text' | null
    urlencoded: SendKv[]
    formdata: SendKv[]
    binaryPath: string | null
  }
  timeoutMs: number
  followRedirects: boolean
  verifyTls: boolean
  proxyMode?: 'system' | 'none' | 'custom'
  proxyUrl?: string
}

export type SendKv = { key: string; value: string; enabled: boolean }

export interface ResponseDto {
  ok: boolean
  cancelled: boolean
  error: string | null
  status: number | null
  statusText: string | null
  headers: [string, string][]
  contentType: string
  bodyText: string
  /** 二进制类响应（image/*）的 base64；文本类为 null */
  bodyBase64?: string | null
  bodyTruncated: boolean
  bodySize: number
  timeMs: number
  /** 请求头 / 请求体 / 响应头在 HTTP/1.1 报文里的字节数（Postman Size 面板；旧版 DTO 可能缺省） */
  requestHeadersSize?: number
  requestBodySize?: number
  responseHeadersSize?: number
  timing?: TimingDto | null
  injection?: InjectionDto | null
  credentialNotice?: string | null
}

/** Postman Response Time 七阶段（毫秒）；null = 该阶段未发生（缓存/IP 直连），展示为 Cache */
export interface TimingDto {
  prepareMs: number
  /** 初始化连接器（对应 Postman Socket Initialization） */
  socketMs?: number | null
  dnsMs: number | null
  tcpMs: number | null
  /** 等待响应头（含 TLS 握手与服务端处理） */
  ttfbMs: number | null
  downloadMs: number | null
  /** 处理响应体（对应 Postman Process） */
  processMs?: number | null
  totalMs: number
}

/* ---------- 凭证（阶段 C） ---------- */

export interface CredentialConfig {
  enabled: boolean
  scope: 'folder' | 'collection'
  token: { enabled: boolean; jsonPath: string; headerName: string; template: string }
  cookies: { enabled: boolean }
}

export function defaultCredConfig(): CredentialConfig {
  return {
    enabled: true,
    scope: 'folder',
    token: {
      enabled: true,
      jsonPath: 'data.token',
      headerName: 'Authorization',
      template: 'Bearer {{token}}',
    },
    cookies: { enabled: true },
  }
}

export interface InjectionDto {
  kind: 'plan' | 'missing' | 'ambiguous' | 'none'
  sourceName?: string | null
  headerName?: string | null
  cookieApplied?: boolean
  reason?: string | null
}

export interface StoredCredential {
  token?: string | null
  cookies?: string | null
  host?: string | null
  obtainedAt?: number | null
}

export interface HistoryEntry {
  id: number
  requestId: string
  statusCode: number | null
  statusText: string | null
  durationMs: number
  error: string | null
  createdAt: number
}

/** 从请求 config 组装发送参数（timeout/redirects/tls 默认值先内置，请求级设置 UI 在 B 后半段） */
export function buildSendSpec(config: RequestConfig): SendSpec {
  const mode = bodyOf(config)
  const st = settingsOf(config)
  return {
    method: String(config.method ?? 'GET'),
    url: String(config.url ?? ''),
    query: (config.query ?? []) as SendKv[],
    headers: (config.headers ?? []) as SendKv[],
    body: {
      mode: mode.mode,
      raw: mode.raw.text,
      rawLang: mode.raw.lang,
      urlencoded: mode.urlencoded,
      formdata: mode.formdata,
      binaryPath: mode.binary.path || null,
    },
    timeoutMs: st.timeoutMs,
    followRedirects: st.followRedirects,
    verifyTls: st.verifyTls,
    proxyMode: st.proxyMode,
    proxyUrl: st.proxyUrl,
  }
}

/* ---------- 请求级设置 ---------- */

export interface ReqSettings {
  timeoutMs: number
  followRedirects: boolean
  verifyTls: boolean
  proxyMode: 'system' | 'none' | 'custom'
  proxyUrl: string
}

export function settingsOf(config: RequestConfig): ReqSettings {
  const s = (config.settings ?? {}) as Partial<ReqSettings>
  return {
    timeoutMs: s.timeoutMs ?? 30_000,
    followRedirects: s.followRedirects ?? true,
    verifyTls: s.verifyTls ?? true,
    proxyMode: s.proxyMode ?? 'system',
    proxyUrl: s.proxyUrl ?? '',
  }
}

export function patchSettings(config: RequestConfig, patch: Partial<ReqSettings>) {
  Object.assign(config, { settings: { ...settingsOf(config), ...patch } })
}

/* ---------- SSE ---------- */

export interface SseEvent {
  type: 'open' | 'event' | 'error' | 'done'
  status?: number | null
  message?: string
  /** done 事件的结束原因（server-closed / cancelled / size-cap 等） */
  reason?: string
  event?: string | null
  id?: string | null
  data?: string
  ts?: number
}

export interface SseState {
  connected: boolean
  opening: boolean
  events: SseEvent[]
  doneReason?: string
}

export interface ImportResult {
  collectionId: string
  folders: number
  requests: number
  skipped: number
}

/* ---------- gRPC（阶段 D） ---------- */

export interface GrpcSpec {
  endpoint: string
  tls: boolean
  verifyTls: boolean
  /** 自定义 CA 证书（PEM，追加到系统信任根） */
  caPem: string | null
  protoSource: string
  service: string
  method: string
  metadata: SendKv[]
  bodyJson: string
  timeoutMs: number
}

export interface GrpcResultDto {
  ok: boolean
  cancelled: boolean
  error: string | null
  grpcStatus: number | null
  grpcStatusName: string | null
  bodyJson: string
  metadata: [string, string][]
  timeMs: number
  injection?: InjectionDto | null
}

export interface GrpcServiceInfo {
  name: string
  methods: string[]
}

export interface GrpcState {
  loading: boolean
  result: GrpcResultDto | null
}

export function buildGrpcSpec(config: RequestConfig, st: ReqSettings): GrpcSpec {
  return {
    endpoint: String(config.endpoint ?? ''),
    tls: Boolean(config.tls),
    verifyTls: st.verifyTls,
    caPem: String(config.caPem ?? '') || null,
    protoSource: String((config.proto as { content?: string } | undefined)?.content ?? ''),
    service: String(config.service ?? ''),
    method: String(config.method ?? ''),
    metadata: (config.metadata ?? []) as SendKv[],
    bodyJson: String(config.bodyJson ?? '{}'),
    timeoutMs: st.timeoutMs,
  }
}
