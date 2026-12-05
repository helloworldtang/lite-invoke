/** 凭证提取与注入解析（方案 A 的 CLI 简版，对齐 lite-invoke-client 语义） */

export interface CredentialConfig {
  enabled: boolean
  scope: 'folder' | 'collection'
  token: { enabled: boolean; jsonPath: string; headerName: string; template: string }
  cookies: { enabled: boolean }
}

export interface CredRequest {
  id: string
  folderId?: string | null
  name: string
  type: string
  config: string
  credentialConfig?: string | null
}

/** 点号路径 + 数组下标取值：data.items[0].token */
export function jsonPathGet(root: unknown, path: string): string | null {
  let cur: unknown = root
  for (const seg of path.split('.')) {
    const s = seg.trim()
    if (!s) continue
    const m = s.match(/^([^\[]*)((?:\[\d+\])*)$/)
    if (!m) return null
    const [, name, idxPart] = m
    if (name) {
      if (cur === null || typeof cur !== 'object') return null
      cur = (cur as Record<string, unknown>)[name]
    }
    if (idxPart) {
      for (const idx of idxPart.match(/\[(\d+)\]/g) ?? []) {
        const i = Number(idx.slice(1, -1))
        if (!Array.isArray(cur)) return null
        cur = cur[i]
      }
    }
  }
  if (cur === null || cur === undefined) return null
  if (typeof cur === 'string') return cur
  if (typeof cur === 'number' || typeof cur === 'boolean') return String(cur)
  return null
}

export function parseCredConfig(raw: string | null | undefined): CredentialConfig | null {
  if (!raw) return null
  try {
    const v = JSON.parse(raw) as CredentialConfig
    return v.enabled ? v : null
  } catch {
    return null
  }
}

export interface Injection {
  headerName: string
  headerValue: string
}

/** 集合导出 JSON 里的文件夹节点（含父链，见 cloud.rs build_collection_payload） */
export interface FolderNode {
  id: string
  parentId?: string | null
}

/** 方案 A：显式 credential_source_id > 文件夹祖先链（沿 parentId 上溯，最近优先）> 集合级唯一；源不注入自己。
 *  契约：contracts/credential-injection.json（与客户端 resolve_for_request 对齐） */
export function resolveInjection(
  collection: CredRequest[],
  requestId: string,
  captured: Map<string, string>,
  folders: FolderNode[] = [],
): Injection | null {
  const req = collection.find(r => r.id === requestId)
  if (!req) return null
  if (parseCredConfig(req.credentialConfig)) return null // 凭证源不注入自己

  const sources = collection.filter(r => parseCredConfig(r.credentialConfig))
  const pick = (srcId: string): Injection | null => {
    const token = captured.get(srcId)
    if (!token) return null
    const cfg = parseCredConfig(collection.find(r => r.id === srcId)?.credentialConfig)
    if (!cfg?.token.enabled) return null
    const template = cfg.token.template || '{{token}}'
    const headerName = cfg.token.headerName || 'Authorization'
    return { headerName, headerValue: template.replace('{{token}}', token) }
  }

  // 1. 显式指定
  const reqFull = req as CredRequest & { credentialSourceId?: string | null }
  if (reqFull.credentialSourceId) return pick(reqFull.credentialSourceId)

  // 2. 文件夹祖先链（最近优先，沿 parentId 上溯；30 层护栏对齐客户端）
  const folderChain: string[] = []
  let cur = req.folderId ?? null
  let guard = 0
  while (cur && guard++ < 30) {
    folderChain.push(cur)
    cur = folders.find(f => f.id === cur)?.parentId ?? null
  }
  for (const fid of folderChain) {
    const src = sources.find(
      r => r.folderId === fid && parseCredConfig(r.credentialConfig)?.scope === 'folder',
    )
    if (src) return pick(src.id)
  }

  // 3. 集合级唯一
  const collScoped = sources.filter(
    r => parseCredConfig(r.credentialConfig)?.scope === 'collection',
  )
  if (collScoped.length === 1) return pick(collScoped[0].id)
  return null
}
