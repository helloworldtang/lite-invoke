/** 版本更新提醒：每 24h 查一次 npm registry，有新版在命令尾部打一行 stderr 提示（--json 模式下 stdout 不受影响）。
 *  设计约束：任何失败静默（网络/解析/状态写），绝不影响命令本身；
 *  LITEINVOKE_SKIP_UPDATE_CHECK=1 可关；超时 3s 兜底，不拖慢日常使用。 */
import * as fs from 'node:fs'
import * as os from 'node:os'
import * as path from 'node:path'
import { PKG_NAME, VERSION } from './version.js'

const CHECK_INTERVAL_MS = 24 * 60 * 60 * 1000
const FETCH_TIMEOUT_MS = 3000

/** 语义化版本比较：<0 表示 current 旧于 latest；解析失败或任一侧为 pre-release 返回 0（不提醒）。
 *  pre-release 不参与提醒：等正式版发布自然提醒，避免把 rc 推给日常用户。 */
export function compareVersions(current: string, latest: string): number {
  const strip = (v: string): string => v.replace(/^v/, '').split('+')[0]
  const c = strip(current)
  const l = strip(latest)
  if (c.includes('-') || l.includes('-')) return 0
  const parse = (v: string): number[] => v.split('.').map(Number)
  const a = parse(c)
  const b = parse(l)
  if (a.length !== 3 || b.length !== 3 || [...a, ...b].some(Number.isNaN)) return 0
  for (let i = 0; i < 3; i++) {
    if (a[i] !== b[i]) return a[i] - b[i]
  }
  return 0
}

/** 状态文件目录：LITEINVOKE_CACHE_DIR 可覆盖（测试用），默认 ~/.cache/liteinvoke */
export function cacheDir(): string {
  return process.env.LITEINVOKE_CACHE_DIR ?? path.join(os.homedir(), '.cache', 'liteinvoke')
}

export function statePath(): string {
  return path.join(cacheDir(), 'update-check.json')
}

/** 查 registry 的 latest 版本，查不到 / 超时 / 解析失败一律回空串（调用方据此跳过新版判断）。 */
export async function fetchLatestVersion(registry = 'https://registry.npmjs.org'): Promise<string> {
  const ctrl = new AbortController()
  const timer = setTimeout(() => ctrl.abort(), FETCH_TIMEOUT_MS)
  try {
    const r = await fetch(`${registry}/${PKG_NAME}/latest`, { signal: ctrl.signal })
    if (!r.ok) return ''
    const body = (await r.json()) as { version?: string }
    return String(body.version || '')
  } catch {
    return ''
  } finally {
    clearTimeout(timer)
  }
}

/** 命令成功执行后调用：必要时查新版并提示（同版本 24h 内只查一次）。 */
export async function maybeNotifyUpdate(
  current: string,
  registry = 'https://registry.npmjs.org',
): Promise<void> {
  if (process.env.LITEINVOKE_SKIP_UPDATE_CHECK === '1') return
  const file = statePath()
  try {
    const st = JSON.parse(fs.readFileSync(file, 'utf-8')) as { version?: string; ts?: number }
    if (st.version === current && Date.now() - (st.ts ?? 0) < CHECK_INTERVAL_MS) return
  } catch {
    /* 无状态文件 → 查 */
  }
  let latest = ''
  try {
    latest = await fetchLatestVersion(registry)
  } catch {
    /* 网络失败静默，明天再查 */
  }
  // 状态落盘失败不纠
  try {
    fs.mkdirSync(path.dirname(file), { recursive: true })
    fs.writeFileSync(file, JSON.stringify({ version: current, ts: Date.now(), latest }))
  } catch {
    /* 状态写失败不纠 */
  }
  if (latest && compareVersions(current, latest) < 0) {
    process.stderr.write(`↗ 发现新版 v${latest}（当前 v${current}）：npm i -g ${PKG_NAME} 升级\n`)
  }
}
