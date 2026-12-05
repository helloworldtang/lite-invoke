/** LiteInvoke 集合 JSON 类型与解析（与 lite-invoke-client 同格式） */

export interface Collection {
  kind: string
  version: number
  id: string
  name: string
  description?: string
  folders: unknown[]
  requests: CollectionRequest[]
}

export interface CollectionRequest {
  id: string
  folderId?: string | null
  name: string
  description?: string
  type: 'http' | 'sse' | 'grpc'
  sortOrder: number
  /** 请求配置 JSON 字符串：{method,url,query,headers,body} */
  config: string
  credentialConfig?: string | null
  credentialSourceId?: string | null
}

export interface HttpConfig {
  method: string
  url: string
  query: { key: string; value: string; enabled: boolean }[]
  headers: { key: string; value: string; enabled: boolean }[]
  body: { mode: 'none' | 'raw' | 'urlencoded' | 'formdata' | 'binary'; raw?: { lang?: string; text?: string }; urlencoded?: { key: string; value: string; enabled: boolean }[] }
}

export function parseCollection(jsonText: string): Collection {
  const v = JSON.parse(jsonText) as Collection
  if (v.kind !== 'liteinvoke-collection' || !Array.isArray(v.requests)) {
    throw new Error('不是有效的 LiteInvoke 集合文件（需要 kind=liteinvoke-collection）')
  }
  return v
}

export function parseHttpConfig(configJson: string): HttpConfig {
  const c = JSON.parse(configJson || '{}') as Partial<HttpConfig>
  return {
    method: (c.method ?? 'GET').toUpperCase(),
    url: c.url ?? '',
    query: Array.isArray(c.query) ? c.query : [],
    headers: Array.isArray(c.headers) ? c.headers : [],
    body: c.body ?? { mode: 'none' },
  }
}

/** 拼接启用中的 query 参数到 URL（幂等：已带 query 则追加） */
export function buildUrl(url: string, query: HttpConfig['query']): string {
  const enabled = query.filter(q => q.enabled && q.key)
  if (enabled.length === 0) return url
  const sep = url.includes('?') ? '&' : '?'
  const qs = enabled.map(q => `${encodeURIComponent(q.key)}=${encodeURIComponent(q.value)}`).join('&')
  return url + sep + qs
}
