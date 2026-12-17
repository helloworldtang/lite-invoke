/** 新版提醒：版本比较纯函数 + 带「假 registry」的行为（本地 http 服务替代 registry.npmjs.org）。 */
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import { createServer, type Server } from 'node:http'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { cacheDir, compareVersions, fetchLatestVersion, maybeNotifyUpdate } from '../src/update-check.js'

describe('compareVersions', () => {
  it('按语义化版本比较，<0 表示 current 旧于 latest', () => {
    expect(compareVersions('0.2.4', '0.2.5')).toBeLessThan(0)
    expect(compareVersions('0.2.5', '0.2.4')).toBeGreaterThan(0)
    expect(compareVersions('0.2.4', '0.2.4')).toBe(0)
    expect(compareVersions('0.2.4', '0.10.0')).toBeLessThan(0)
    expect(compareVersions('1.0.0', '0.99.99')).toBeGreaterThan(0)
  })

  it('pre-release 与解析失败一律不提醒（返回 0），不把 rc 推给日常用户', () => {
    expect(compareVersions('0.2.4', '0.3.0-rc.1')).toBe(0)
    expect(compareVersions('0.3.0-rc.1', '0.3.0')).toBe(0)
    expect(compareVersions('abc', '0.2.5')).toBe(0)
    expect(compareVersions('0.2', '0.2.5')).toBe(0)
    expect(compareVersions('v0.2.4', '0.2.5')).toBeLessThan(0)
  })
})

describe('maybeNotifyUpdate（假 registry）', () => {
  let server: Server
  let registry: string
  let cache: string
  let latest = '0.2.5'
  let hits = 0

  beforeAll(async () => {
    cache = mkdtempSync(join(tmpdir(), 'liteinvoke-uc-'))
    server = createServer((req, res) => {
      hits++
      if (req.url === '/liteinvoke-cli/latest') {
        res.setHeader('content-type', 'application/json')
        res.end(JSON.stringify({ version: latest }))
      } else {
        res.statusCode = 404
        res.end()
      }
    })
    await new Promise<void>(r => server.listen(0, '127.0.0.1', () => r()))
    registry = `http://127.0.0.1:${(server.address() as { port: number }).port}`
    process.env.LITEINVOKE_CACHE_DIR = cache
  })
  afterAll(async () => {
    await new Promise<void>(r => server.close(() => r()))
    rmSync(cache, { recursive: true, force: true })
  })
  afterEach(() => {
    delete process.env.LITEINVOKE_SKIP_UPDATE_CHECK
    rmSync(join(cache, 'update-check.json'), { force: true })
    vi.restoreAllMocks()
  })

  it('cacheDir 跟随 LITEINVOKE_CACHE_DIR', () => {
    expect(cacheDir()).toBe(cache)
  })

  it('有新版：stderr 打一行提示，并写状态文件', async () => {
    const err = vi.spyOn(process.stderr, 'write').mockImplementation(() => true)
    await maybeNotifyUpdate('0.2.4', registry)
    expect(err).toHaveBeenCalledTimes(1)
    expect(String(err.mock.calls[0][0])).toMatch(/发现新版 v0\.2\.5/)
    const st = JSON.parse(readFileSync(join(cache, 'update-check.json'), 'utf8'))
    expect(st).toMatchObject({ version: '0.2.4', latest: '0.2.5' })
  })

  it('已是最新：不提示', async () => {
    const err = vi.spyOn(process.stderr, 'write').mockImplementation(() => true)
    await maybeNotifyUpdate('0.2.5', registry)
    expect(err).not.toHaveBeenCalled()
  })

  it('同版本 24h 内只查一次 registry', async () => {
    rmSync(join(cache, 'update-check.json'), { force: true })
    hits = 0
    await maybeNotifyUpdate('0.2.5', registry)
    await maybeNotifyUpdate('0.2.5', registry)
    expect(hits).toBe(1)
    writeFileSync(join(cache, 'update-check.json'), JSON.stringify({ version: '0.2.4', ts: Date.now() }))
    await maybeNotifyUpdate('0.2.5', registry)
    expect(hits).toBe(2)
  })

  it('LITEINVOKE_SKIP_UPDATE_CHECK=1 直接跳过', async () => {
    process.env.LITEINVOKE_SKIP_UPDATE_CHECK = '1'
    hits = 0
    await maybeNotifyUpdate('0.2.4', registry)
    expect(hits).toBe(0)
  })

  it('registry 不可达：静默，不抛错', async () => {
    const err = vi.spyOn(process.stderr, 'write').mockImplementation(() => true)
    await expect(maybeNotifyUpdate('0.2.4', 'http://127.0.0.1:1')).resolves.toBeUndefined()
    expect(err).not.toHaveBeenCalled()
    expect(await fetchLatestVersion('http://127.0.0.1:1')).toBe('')
  })
})
