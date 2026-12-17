#!/usr/bin/env node
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { formatReport, runCollection } from './runner.js'
import { parseCollection } from './collection.js'

// 版本号只认 package.json（dist/ 上一级即包根），不手写——曾漂移到 0.1.0-alpha
const { version: VERSION } = createRequire(import.meta.url)('../package.json') as { version: string }

const [, , cmd, ...args] = process.argv

function usage(): never {
  console.log(`LiteInvoke CLI v${VERSION}

用法:
  liteinvoke run <collection.json> [--json]   顺序执行集合内 HTTP 请求
  liteinvoke --version                        版本号
  liteinvoke --help                           本帮助`)
  process.exit(0)
}

if (!cmd || cmd === '--help' || cmd === '-h') usage()

if (cmd === '--version' || cmd === '-v') {
  console.log(VERSION)
  process.exit(0)
}

if (cmd === 'run') {
  const file = args[0]
  const asJson = args.includes('--json')
  if (!file) {
    console.error('用法: liteinvoke run <collection.json> [--json]')
    process.exit(1)
  }
  let collection
  try {
    collection = parseCollection(readFileSync(file, 'utf8'))
  } catch (e) {
    console.error('集合解析失败：' + (e instanceof Error ? e.message : String(e)))
    process.exit(1)
  }
  const results = await runCollection(collection)
  if (asJson) {
    console.log(JSON.stringify(results, null, 2))
  } else {
    console.log(`\n集合「${collection.name}」运行结果：\n`)
    console.log(formatReport(results))
  }
  const failed = results.filter(r => !r.ok).length
  process.exit(failed > 0 ? 1 : 0)
} else {
  console.error(`未知命令：${cmd}（--help 查看用法）`)
  process.exit(1)
}
