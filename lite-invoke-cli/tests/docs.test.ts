/**
 * 文档与下载页里的命令示例必须真的能跑。
 *
 * 起因：CLI 的 README 曾写着「⬜ 凭证注入」而代码早已实现；下载页 / 首页 / 插件 SKILL
 * 里的 `liteinvoke …` 示例靠手抄。共同点：不报错、不测试，只有真人复制粘贴时才炸，
 * 而文档正是用户最先读的东西。
 *
 * 真值取自 src/cli.ts（不是手写清单）：子命令来自 `cmd === 'xxx'` 分支，
 * 选项来自源码里的 `'--xxx'` 字面量。CLI 改了，这里自动跟着变。
 */
import { describe, expect, it } from 'vitest'
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'

const REPO = join(fileURLToPath(new URL('..', import.meta.url)), '..')

interface CliSurface {
  commands: Set<string>
  flags: Set<string>
}

/** 从 cli.ts 解析出真值：`cmd === 'run'` 这类分支是子命令，'--json' 这类字面量是选项。 */
function parseCliSurface(): CliSurface {
  const src = readFileSync(join(REPO, 'lite-invoke-cli/src/cli.ts'), 'utf8')
  const commands = new Set<string>()
  for (const m of src.matchAll(/cmd === '([a-z][a-z-]*)'/g)) commands.add(m[1])
  const flags = new Set<string>()
  for (const m of src.matchAll(/'(--[a-z][a-z-]*)'/g)) flags.add(m[1])
  return { commands, flags }
}

const DIAGRAM_CHARS = /[─│┌└┐┘├┤┬┴┼▶◀→←↔━┃╱╲]/

function walkMd(dir: string): string[] {
  if (!existsSync(dir)) return []
  const out: string[] = []
  for (const name of readdirSync(dir)) {
    if (name === 'node_modules' || name === 'target' || name === 'dist') continue
    const p = join(dir, name)
    if (statSync(p).isDirectory()) out.push(...walkMd(p))
    else if (name.endsWith('.md')) out.push(p)
  }
  return out
}

interface Example {
  file: string
  line: number
  tokens: string[]
}

/** 极简 shell 分词：去注释、识别引号。 */
function tokenize(line: string): string[] {
  const noComment = line.replace(/\s#.*$/, '')
  const tokens: string[] = []
  for (const m of noComment.matchAll(/"([^"]*)"|'([^']*)'|(\S+)/g)) tokens.push(m[1] ?? m[2] ?? m[3])
  return tokens
}

/**
 * 收集「会被复制走」的 `liteinvoke …` 行：
 * - Markdown（README / CLAUDE.md / docs / 插件 SKILL）：围栏代码块与表格行，刻意不取散文
 * - 下载页 / 首页：`<div class="code">` 里 `$` 之后、复制按钮之前的命令文本
 */
function collectExamples(): Example[] {
  const out: Example[] = []
  const mdFiles = [
    join(REPO, 'README.md'),
    join(REPO, 'CLAUDE.md'),
    join(REPO, 'lite-invoke-cli/README.md'),
    ...walkMd(join(REPO, 'docs')),
    ...walkMd(join(REPO, 'lite-invoke-plugins')),
  ]
  for (const f of mdFiles) {
    if (!existsSync(f)) continue
    let inFence = false
    readFileSync(f, 'utf8').split('\n').forEach((line, i) => {
      const stripped = line.trim()
      if (stripped.startsWith('```')) {
        inFence = !inFence
        return
      }
      if (!inFence && !stripped.startsWith('|')) return
      if (DIAGRAM_CHARS.test(line)) return
      const m = /^\s*(?:\$|>)?\s*\|?\s*`?\s*(liteinvoke\s+\S.*)$/.exec(stripped)
      if (m) out.push({ file: relative(REPO, f), line: i + 1, tokens: tokenize(m[1].replace(/[|`]+$/, '')) })
    })
  }
  for (const page of ['download.html', 'landing.html']) {
    const f = join(REPO, 'lite-invoke-server/static', page)
    if (!existsSync(f)) continue
    const html = readFileSync(f, 'utf8')
    for (const m of html.matchAll(/<span class="prompt">\$<\/span>\s*(liteinvoke\s+[^<]*?)\s*<button/g)) {
      const line = html.slice(0, m.index).split('\n').length
      out.push({ file: relative(REPO, f), line, tokens: tokenize(m[1]) })
    }
  }
  return out
}

describe('文档里的命令示例', () => {
  const surface = parseCliSurface()

  it('能从 cli.ts 解析出真值（否则下面的断言会退化成空断言）', () => {
    expect(surface.commands).toEqual(new Set(['run', 'doctor']))
    expect(surface.flags).toEqual(new Set(['--json', '--help', '--version']))
  })

  it('示例提取有效（数量下限，防正则失配后退化成空断言）', () => {
    const examples = collectExamples()
    expect(examples.length).toBeGreaterThanOrEqual(4)
  })

  it('每条示例的子命令与选项都必须存在', () => {
    const problems: string[] = []
    for (const { file, line, tokens } of collectExamples()) {
      const [, sub, ...rest] = tokens
      if (!sub || sub.startsWith('-')) continue
      if (!surface.commands.has(sub)) {
        problems.push(`${file}:${line} 子命令不存在 \`${sub}\` → ${tokens.join(' ')}`)
        continue
      }
      for (const tok of rest) {
        if (tok.startsWith('--') && !surface.flags.has(tok)) {
          problems.push(`${file}:${line} 选项不存在 \`${tok}\` → ${tokens.join(' ')}`)
        }
      }
    }
    expect(problems, `文档里有 ${problems.length} 条示例跑不通：\n${problems.join('\n')}`).toEqual([])
  })
})
