#!/usr/bin/env node
import { readFileSync } from 'node:fs'
import { formatReport, runCollection } from './runner.js'
import { parseCollection } from './collection.js'
import { PKG_NAME, VERSION, binName } from './version.js'
import { maybeNotifyUpdate } from './update-check.js'
import { doctor } from './doctor.js'

// 本文件有顶层执行（无命令即退出），不能被 import；可测的逻辑都在 version/update-check/doctor 里。

function usage(name: string): never {
  console.log(`LiteInvoke CLI v${VERSION}

用法:
  ${name} run <collection.json> [--json]   顺序执行集合内 HTTP 请求
  ${name} doctor [collection.json]         环境自检：版本 / 新版 / 集合文件解析
  ${name} --version                        版本号
  ${name} --help                           本帮助`)
  process.exit(0)
}

/** 失败出口：--json 模式下错误也走 stdout 的 JSON（脚本只读 stdout）；退出码 1。 */
function fail(msg: string, asJson = false): never {
  if (asJson) console.log(JSON.stringify({ error: msg }))
  else console.error(msg)
  process.exit(1)
}

const [, , cmd, ...args] = process.argv
const name = binName()

if (!cmd || cmd === '--help' || cmd === '-h') usage(name)

if (cmd === '--version' || cmd === '-v') {
  console.log(VERSION)
  process.exit(0)
}

if (cmd === 'run') {
  const file = args.find(a => !a.startsWith('-'))
  const asJson = args.includes('--json')
  if (!file) fail(`用法: ${name} run <collection.json> [--json]`)
  let collection
  try {
    collection = parseCollection(readFileSync(file, 'utf8'))
  } catch (e) {
    fail('集合解析失败：' + (e instanceof Error ? e.message : String(e)), asJson)
  }
  const results = await runCollection(collection)
  if (asJson) {
    console.log(JSON.stringify(results, null, 2))
  } else {
    console.log(`\n集合「${collection.name}」运行结果：\n`)
    console.log(formatReport(results))
  }
  const failed = results.filter(r => !r.ok).length
  // 新版提醒走 stderr、3s 兜底、失败静默，不影响结果与退出码
  await maybeNotifyUpdate(VERSION)
  process.exit(failed > 0 ? 1 : 0)
}

if (cmd === 'doctor') {
  const file = args.find(a => !a.startsWith('-'))
  const report = await doctor(file)
  // 集合文件体检不过 → 退出码 1（--json 与否一致，CI 可直接当门禁）
  if (report.collection && !report.collection.ok) process.exitCode = 1
  if (args.includes('--json')) {
    console.log(JSON.stringify(report, null, 2))
  } else {
    console.log(`LiteInvoke CLI v${report.cli}（node ${report.node}，${PKG_NAME}）`)
    if (!report.latest) console.log('· registry 查询失败（网络？），跳过新版检查')
    else if (report.outdated) console.log(`↗ 有新版 v${report.latest}：npm i -g ${PKG_NAME} 升级`)
    else console.log('✓ 已是最新')
    if (report.collection) {
      const c = report.collection
      if (!c.ok) {
        console.log(`✗ 集合 ${c.file}：${c.error}`)
      } else {
        const notes = [
          c.unsupported ? `${c.unsupported} 个 SSE/gRPC 请求 CLI 不支持（会标失败）` : '',
          c.emptyUrls ? `${c.emptyUrls} 个请求 URL 为空` : '',
        ].filter(Boolean)
        console.log(`✓ 集合 ${c.file}：「${c.name}」${c.requests} 个请求，凭证源 ${c.credentialSources} 个${notes.length ? '；' + notes.join('；') : ''}`)
      }
    }
  }
} else {
  fail(`未知命令：${cmd}（--help 查看用法）`)
}
