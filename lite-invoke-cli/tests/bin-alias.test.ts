/**
 * bin 双名契约：`liteinvoke` 与 `liteinvoke-cli` 必须同时可用且指向同一入口。
 *
 * 起因：包名 liteinvoke-cli、命令名 liteinvoke——用户装完第一反应敲包名，command not found。
 * 别名只在 package.json 的 bin 里声明，没有代码引用；重构改回单名不报错、不测试，
 * 只有用户敲 `liteinvoke-cli` 时才炸。help 跟随调用名与 README 的别名说明一并锁住。
 */
import { describe, expect, it } from 'vitest'
import { readFileSync } from 'node:fs'
import { binName, PKG_NAME, VERSION } from '../src/version.js'

const pkg = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'))
const readme = readFileSync(new URL('../README.md', import.meta.url), 'utf8')

describe('bin 双名 (liteinvoke / liteinvoke-cli)', () => {
  it('bin 同时声明两个命令名，指向同一入口，且不带 ./ 前缀（npm 会静默剥掉）', () => {
    expect(pkg.bin).toEqual({ liteinvoke: 'bin/liteinvoke.js', 'liteinvoke-cli': 'bin/liteinvoke.js' })
  })

  it('包名与命令名可以不同：包名是 liteinvoke-cli，主命令名是 liteinvoke', () => {
    expect(PKG_NAME).toBe('liteinvoke-cli')
    expect(Object.keys(pkg.bin)).toContain('liteinvoke')
  })

  it('help/usage 跟随实际调用名（npm shim 名 = 用户敲的命令）', () => {
    expect(binName('/usr/local/bin/liteinvoke-cli')).toBe('liteinvoke-cli')
    expect(binName('/usr/local/bin/liteinvoke')).toBe('liteinvoke')
    expect(binName('/repo/lite-invoke-cli/bin/liteinvoke.js')).toBe('liteinvoke')
    expect(binName('')).toBe('liteinvoke')
  })

  it('版本号来自 package.json，不是手写常量', () => {
    expect(VERSION).toBe(pkg.version)
    expect(VERSION).toMatch(/^\d+\.\d+\.\d+$/)
  })

  it('README 说明命令名与别名', () => {
    expect(readme).toMatch(/liteinvoke-cli/)
    expect(readme).toMatch(/`liteinvoke`/)
  })
})
