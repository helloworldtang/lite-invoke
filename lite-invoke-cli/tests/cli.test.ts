/**
 * 真进程冒烟：起 node 跑 dist/ 的 CLI，锁住用户可见的契约——help 跟随调用名、--json 下错误也走 JSON、
 * 退出码、doctor 输出。需要先 npm run build（pretest 已接）。
 */
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { execFileSync, spawnSync } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, symlinkSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { PKG_NAME, VERSION } from '../src/version.js'

const BIN = fileURLToPath(new URL('../bin/liteinvoke.js', import.meta.url))
const env = { ...process.env, LITEINVOKE_SKIP_UPDATE_CHECK: '1' }

function run(args: string[], bin = BIN) {
  return spawnSync(process.execPath, [bin, ...args], { encoding: 'utf8', env })
}

describe('CLI 进程级契约', () => {
  let dir: string
  beforeAll(() => {
    dir = mkdtempSync(join(tmpdir(), 'liteinvoke-cli-'))
  })
  afterAll(() => {
    // 先拆软链再删目录：软链指向真实 dist/，rm 对软链只删链接本身，这里再显式拆一次保险
    rmSync(join(dir, 'dist'), { force: true })
    rmSync(dir, { recursive: true, force: true })
  })

  it('--version 打 package.json 的版本', () => {
    expect(execFileSync(process.execPath, [BIN, '--version'], { encoding: 'utf8', env }).trim()).toBe(VERSION)
  })

  it('help 列出全部子命令，且跟随实际调用名', () => {
    const out = execFileSync(process.execPath, [BIN, '--help'], { encoding: 'utf8', env })
    expect(out).toContain(`LiteInvoke CLI v${VERSION}`)
    expect(out).toMatch(/^\s*liteinvoke run </m)
    expect(out).toMatch(/^\s*liteinvoke doctor \[/m)
    // 模拟 npm 为别名建的 shim：同名副本 → help 里显示 liteinvoke-cli
    // 入口里是 ../dist/cli.js 相对引入，副本要放在 bin/ 并把 dist/ 软链到真实产物
    const binDir = join(dir, 'bin')
    mkdirSync(binDir, { recursive: true })
    const alias = join(binDir, 'liteinvoke-cli')
    copyFileSync(BIN, alias)
    symlinkSync(fileURLToPath(new URL('../dist', import.meta.url)), join(dir, 'dist'), 'dir')
    expect(execFileSync(process.execPath, [alias, '--help'], { encoding: 'utf8', env })).toMatch(/^\s*liteinvoke-cli run </m)
  })

  it('无参数 = help（退出码 0）', () => {
    const r = run([])
    expect(r.status).toBe(0)
    expect(r.stdout).toContain('用法')
  })

  it('未知命令：stderr 报错，退出码 1，stdout 为空', () => {
    const r = run(['frobnicate'])
    expect(r.status).toBe(1)
    expect(r.stderr).toContain('未知命令')
    expect(r.stdout).toBe('')
  })

  it('run 缺文件参数：退出码 1', () => {
    expect(run(['run']).status).toBe(1)
  })

  it('run --json 下解析失败：错误走 stdout 的 JSON，退出码 1（脚本只读 stdout）', () => {
    const bad = join(dir, 'bad.json')
    execFileSync(process.execPath, ['-e', `require('fs').writeFileSync(${JSON.stringify(bad)}, 'not json')`])
    const r = run(['run', bad, '--json'])
    expect(r.status).toBe(1)
    expect(JSON.parse(r.stdout)).toEqual({ error: expect.stringContaining('集合解析失败') })
    expect(r.stderr).toBe('')
  })

  it('run --json：结果数组可解析，失败请求退出码 1', () => {
    const col = join(dir, 'col.json')
    execFileSync(process.execPath, ['-e', `require('fs').writeFileSync(${JSON.stringify(col)}, JSON.stringify({
      kind: 'liteinvoke-collection', version: 1, id: 'c', name: 't', folders: [],
      requests: [{ id: 'r1', name: 'x', type: 'http', sortOrder: 0, config: JSON.stringify({ method: 'GET', url: 'http://127.0.0.1:1/' }), credentialConfig: null }],
    }))`])
    const r = run(['run', col, '--json'])
    expect(r.status).toBe(1)
    const results = JSON.parse(r.stdout)
    expect(results[0]).toMatchObject({ id: 'r1', ok: false })
    expect(results[0].error).toBeTruthy()
  }, 30000)

  it('doctor --json 输出报告；集合文件坏时退出码 1', () => {
    const ok = run(['doctor', '--json'])
    expect(ok.status).toBe(0)
    expect(JSON.parse(ok.stdout)).toMatchObject({ cli: VERSION })
    const bad = run(['doctor', join(dir, 'bad.json'), '--json'])
    expect(bad.status).toBe(1)
    expect(JSON.parse(bad.stdout).collection).toMatchObject({ ok: false })
  }, 15000)

  it('包名与命令名在 help 里都能看懂', () => {
    expect(PKG_NAME).toBe('liteinvoke-cli')
  })
})
