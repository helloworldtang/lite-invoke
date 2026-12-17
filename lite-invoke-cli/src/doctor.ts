/** liteinvoke doctor — 环境自检：Node / CLI 版本、registry 最新版、可选的集合文件解析。
 *  查 registry 失败不阻塞（只影响 outdated 判断）；--json 走 cli.ts 的开关输出本报告。 */
import { readFileSync } from 'node:fs'
import { VERSION } from './version.js'
import { compareVersions, fetchLatestVersion } from './update-check.js'
import { parseCollection } from './collection.js'
import { parseCredConfig } from './cred.js'

export interface CollectionCheck {
  file: string
  ok: boolean
  name?: string
  requests?: number
  credentialSources?: number
  /** SSE / gRPC 请求数：CLI 只跑 HTTP，这些会被标失败 */
  unsupported?: number
  /** URL 为空的请求数：跑起来必然 ERR */
  emptyUrls?: number
  error?: string
}

export interface DoctorReport {
  node: string
  cli: string
  latest: string
  outdated: boolean
  collection?: CollectionCheck
}

/** 解析集合文件并给出可执行的提示（不发送任何请求）。 */
export function inspectCollection(file: string): CollectionCheck {
  try {
    const c = parseCollection(readFileSync(file, 'utf8'))
    const urlOf = (configJson: string): string => {
      try {
        return String(JSON.parse(configJson || '{}').url ?? '')
      } catch {
        return ''
      }
    }
    return {
      file,
      ok: true,
      name: c.name,
      requests: c.requests.length,
      credentialSources: c.requests.filter(r => parseCredConfig(r.credentialConfig)).length,
      unsupported: c.requests.filter(r => r.type !== 'http').length,
      emptyUrls: c.requests.filter(r => !urlOf(r.config)).length,
    }
  } catch (e) {
    return { file, ok: false, error: e instanceof Error ? e.message : String(e) }
  }
}

export async function doctor(file?: string, registry?: string): Promise<DoctorReport> {
  // fetchLatestVersion 查不到回空串：outdated 随之为 false，不阻塞体检
  const latest = await fetchLatestVersion(registry)
  return {
    node: process.version,
    cli: VERSION,
    latest,
    outdated: compareVersions(VERSION, latest) < 0,
    collection: file ? inspectCollection(file) : undefined,
  }
}
