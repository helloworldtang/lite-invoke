#!/usr/bin/env node
// 读取 LiteInvoke 集合 JSON：列出接口清单或输出单接口详情
// 用法: node read-collection.mjs <collection.json> [接口id或名称关键字]
import { readFileSync } from 'node:fs'

const [, , file, query] = process.argv
if (!file) {
  console.error('用法: node read-collection.mjs <collection.json> [接口id或名称关键字]')
  process.exit(1)
}

const v = JSON.parse(readFileSync(file, 'utf8'))
if (v.kind !== 'liteinvoke-collection') {
  console.error('不是 LiteInvoke 集合（kind !== liteinvoke-collection）')
  process.exit(1)
}

const cfg = s => { try { return JSON.parse(s || '{}') } catch { return {} } }
const rows = (v.requests ?? []).map(r => {
  const c = cfg(r.config)
  return { id: r.id, name: r.name, method: (c.method ?? 'GET').toUpperCase(), url: c.url ?? '', type: r.type }
})

if (!query) {
  for (const r of rows) console.log(`${r.method.padEnd(7)} ${r.url}   # ${r.name} (${r.id})`)
  console.log(`\n共 ${rows.length} 个接口。查看详情：read-collection.mjs <file> <接口id或名称>`)
} else {
  const hit = rows.find(r => r.id === query || r.name.includes(query))
  if (!hit) { console.error(`找不到接口：${query}`); process.exit(1) }
  const full = (v.requests ?? []).find(r => r.id === hit.id)
  console.log(JSON.stringify(full, null, 2))
}
