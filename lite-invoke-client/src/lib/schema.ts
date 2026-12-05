/** 从 JSON 值推断结构树（Postman Schema 视图的轻量等价物），返回缩进行 */
export function inferSchemaLines(value: unknown): string[] {
  const lines: string[] = []
  walk(value, '', 0)
  return lines

  function typeOf(v: unknown): string {
    if (v === null) return 'null'
    if (Array.isArray(v)) return 'array'
    return typeof v
  }

  function walk(v: unknown, prefix: string, depth: number) {
    if (depth > 6) {
      lines.push(`${prefix}<超过 6 层，已截断>`)
      return
    }
    if (Array.isArray(v)) {
      lines.push(`${prefix}array(${v.length})`)
      const item = v[0]
      if (item !== undefined) walk(item, `${prefix}[0] · `, depth + 1)
      return
    }
    if (v && typeof v === 'object') {
      lines.push(`${prefix}object(${Object.keys(v).length} keys)`)
      for (const [k, val] of Object.entries(v)) {
        if (val !== null && typeof val === 'object') {
          lines.push(`${prefix}${k}:`)
          walk(val, `${prefix}${k}.`, depth + 1)
        } else {
          lines.push(`${prefix}${k}: ${typeOf(val)}`)
        }
      }
      return
    }
    lines.push(`${prefix}${typeOf(v)}`)
  }
}

/** JSON 美化：解析 + 2 空格缩进；失败返回 null */
export function beautifyJson(text: string): { ok: boolean; result: string; error?: string } {
  try {
    return { ok: true, result: JSON.stringify(JSON.parse(text), null, 2) }
  } catch (e) {
    return { ok: false, result: text, error: e instanceof Error ? e.message : String(e) }
  }
}
