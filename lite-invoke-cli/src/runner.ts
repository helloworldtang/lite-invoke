import { buildUrl, parseHttpConfig, type Collection } from './collection.js'
import { jsonPathGet, parseCredConfig, resolveInjection, type CredRequest, type FolderNode } from './cred.js'
import { PKG_NAME, VERSION } from './version.js'

export interface RunResult {
  id: string
  name: string
  method: string
  url: string
  status: number | null
  ok: boolean
  ms: number
  error?: string
  bodyText?: string
}

const TIMEOUT_MS = 30_000

/** 顺序执行集合内全部 HTTP 请求（SSE/gRPC 类型跳过） */
export async function runCollection(collection: Collection): Promise<RunResult[]> {
  const captured = new Map<string, string>()
  const results: RunResult[] = []

  // 阶段 0：凭证源请求先行，捕获 token（方案 A 数据源）
  for (const req of collection.requests) {
    if (parseCredConfig(req.credentialConfig) && req.type === 'http') {
      const r = await runHttpRequest(req.id, req.name, req.config, captured)
      results.push({ ...r, bodyText: undefined })
      if (r.ok && r.bodyText) {
        try {
          const cfg = parseCredConfig(req.credentialConfig)!
          if (cfg.token.enabled && cfg.token.jsonPath) {
            const parsed = JSON.parse(r.bodyText) as unknown
            const token = jsonPathGet(parsed, cfg.token.jsonPath)
            if (token) captured.set(req.id, token)
          }
        } catch { /* 提取失败视为无 token */ }
      }
    }
  }

  // 阶段 1：业务请求（凭证源已跑过的跳过），注入解析命中则补 Authorization
  for (const req of collection.requests) {
    if (parseCredConfig(req.credentialConfig) && req.type === 'http') continue
    if (req.type !== 'http') {
      results.push({ id: req.id, name: req.name, method: '-', url: '-', status: null, ok: false, ms: 0, error: 'CLI 仅支持 HTTP 请求' })
      continue
    }
    const inject = resolveInjection(collection.requests as CredRequest[], req.id, captured, collection.folders as FolderNode[])
    results.push(await runHttpRequest(req.id, req.name, req.config, captured, inject ?? undefined))
  }
  return results
}

async function runHttpRequest(
  id: string,
  name: string,
  configJson: string,
  captured?: Map<string, string>,
  inject?: { headerName: string; headerValue: string },
): Promise<RunResult> {
  const cfg = parseHttpConfig(configJson)
  const url = buildUrl(cfg.url, cfg.query)
  const base: RunResult = { id, name, method: cfg.method, url, status: null, ok: false, ms: 0 }
  if (!url) return { ...base, error: 'URL 为空' }

  const headers: Record<string, string> = {}
  for (const h of cfg.headers) if (h.enabled && h.key) headers[h.key] = h.value
  if (inject && !Object.keys(headers).some(k => k.toLowerCase() === inject.headerName.toLowerCase())) {
    headers[inject.headerName] = inject.headerValue
  }
  // 显式 UA 替代 undici 默认的 "node"：被调方日志能认出是本工具哪个版本发的；集合里手设的 UA 优先
  if (!Object.keys(headers).some(k => k.toLowerCase() === 'user-agent')) {
    headers['User-Agent'] = `${PKG_NAME}/${VERSION}`
  }
  if (cfg.body.mode === 'raw' && cfg.body.raw?.text && !Object.keys(headers).some(k => k.toLowerCase() === 'content-type')) {
    headers['Content-Type'] = cfg.body.raw.lang === 'json' ? 'application/json' : 'text/plain'
  }

  const t0 = Date.now()
  try {
    const init: RequestInit = { method: cfg.method, headers }
    if (cfg.body.mode === 'raw' && cfg.body.raw?.text) init.body = cfg.body.raw.text
    else if (cfg.body.mode === 'urlencoded') {
      headers['Content-Type'] = headers['Content-Type'] ?? 'application/x-www-form-urlencoded'
      init.body = cfg.body.urlencoded!.filter((r: { key: string; value: string; enabled: boolean }) => r.enabled && r.key).map((r: { key: string; value: string; enabled: boolean }) => `${encodeURIComponent(r.key)}=${encodeURIComponent(r.value)}`).join('&')
    }
    const resp = await fetch(url, { ...init, signal: AbortSignal.timeout(TIMEOUT_MS) })
    const bodyText = await resp.text()
    const ms = Date.now() - t0
    return { ...base, status: resp.status, ok: resp.ok, ms, bodyText }
  } catch (e) {
    return { ...base, error: e instanceof Error ? e.message : String(e) }
  }
}

/* ---------- 报告 ---------- */

export function formatReport(results: RunResult[]): string {
  const lines: string[] = []
  for (const r of results) {
    const status = r.error ? `ERR ${r.error}` : r.status === null ? '-' : String(r.status)
    lines.push(`${r.ok ? '✓' : '✗'} ${r.method.padEnd(6)} ${r.url}  →  ${status}  (${r.ms}ms)`)
  }
  const pass = results.filter(r => r.ok).length
  lines.push(`\n${pass}/${results.length} 通过`)
  return lines.join('\n')
}
