import type { BodyConfig, KvRow, RequestConfig } from '../types'

export interface ParsedCurl {
  method: string
  /** 已剥离 query 的 URL（query 拆进 query 行） */
  url: string
  headers: KvRow[]
  query: KvRow[]
  bodyMode: BodyConfig['mode']
  raw: { lang: 'json' | 'text'; text: string }
  urlencoded: KvRow[]
  formdata: KvRow[]
}

export function looksLikeCurl(text: string): boolean {
  return /^\s*\$?\s*curl\b/.test(text)
}

function b64utf8(s: string): string {
  const bytes = new TextEncoder().encode(s)
  let bin = ''
  for (const b of bytes) bin += String.fromCharCode(b)
  return btoa(bin)
}

function safeDecode(s: string): string {
  try {
    return decodeURIComponent(s)
  } catch {
    return s
  }
}

function looksLikeJson(s: string): boolean {
  const t = s.trim()
  return t.startsWith('{') || t.startsWith('[')
}

/** bash 风格分词：处理行续接、单双引号、$'...'、反斜杠转义 */
export function tokenizeShell(input: string): string[] {
  let s = input.replace(/\\\r?\n/g, ' ').trim()
  if (s.startsWith('$ ')) s = s.slice(2)

  const tokens: string[] = []
  let i = 0
  while (i < s.length) {
    const c = s[i]
    if (/\s/.test(c)) {
      i++
      continue
    }
    if (c === "'") {
      let j = i + 1
      let buf = ''
      while (j < s.length && s[j] !== "'") {
        buf += s[j]
        j++
      }
      tokens.push(buf)
      i = j + 1
      continue
    }
    if (c === '"') {
      let j = i + 1
      let buf = ''
      while (j < s.length && s[j] !== '"') {
        if (s[j] === '\\' && j + 1 < s.length && '"\\$'.includes(s[j + 1])) {
          buf += s[j + 1]
          j += 2
        } else {
          buf += s[j]
          j++
        }
      }
      tokens.push(buf)
      i = j + 1
      continue
    }
    if (c === '$' && s[i + 1] === "'") {
      let j = i + 2
      let buf = ''
      while (j < s.length && s[j] !== "'") {
        if (s[j] === '\\' && j + 1 < s.length) {
          const n = s[j + 1]
          buf += n === 'n' ? '\n' : n === 't' ? '\t' : n === 'r' ? '\r' : n
          j += 2
        } else {
          buf += s[j]
          j++
        }
      }
      tokens.push(buf)
      i = j + 1
      continue
    }
    let buf = ''
    while (i < s.length && !/\s/.test(s[i])) {
      if (s[i] === '\\' && i + 1 < s.length) {
        buf += s[i + 1]
        i += 2
        continue
      }
      buf += s[i]
      i++
    }
    tokens.push(buf)
  }
  return tokens
}

const VALUE_FLAGS = new Set([
  '-X', '--request',
  '--url',
  '-H', '--header',
  '-d', '--data', '--data-raw', '--data-binary', '--data-urlencode',
  '-F', '--form',
  '-u', '--user',
  '-A', '--user-agent',
  '-e', '--referer',
  '-b', '--cookie',
  '-o', '--output',
  '-m', '--max-time', '--connect-timeout', '--retry',
])

/** 识别 curl 命令文本为结构化请求。不支持文件上传（-F @file 保留 @ 路径文本）。 */
export function parseCurl(input: string): ParsedCurl {
  const tokens = tokenizeShell(input)
  if (tokens[0] === 'curl') tokens.shift()

  const headers: KvRow[] = []
  const query: KvRow[] = []
  const urlencoded: KvRow[] = []
  const formdata: KvRow[] = []
  const dataParts: string[] = []
  let url = ''
  let method = ''
  let user: string | null = null
  let forceGet = false
  let contentType = ''

  let i = 0
  while (i < tokens.length) {
    const tk = tokens[i]
    if (VALUE_FLAGS.has(tk)) {
      const v = tokens[i + 1] ?? ''
      i += 2
      switch (tk) {
        case '-X':
        case '--request':
          method = v.toUpperCase()
          break
        case '--url':
          url = v
          break
        case '-H':
        case '--header': {
          const idx = v.indexOf(':')
          if (idx > 0) {
            const k = v.slice(0, idx).trim()
            const val = v.slice(idx + 1).trim()
            if (k.toLowerCase() === 'content-type') contentType = val
            headers.push({ key: k, value: val, enabled: true, description: '' })
          }
          break
        }
        case '-d':
        case '--data':
        case '--data-raw':
        case '--data-binary':
        case '--data-urlencode':
          dataParts.push(v)
          break
        case '-F':
        case '--form': {
          const eq = v.indexOf('=')
          if (eq > 0) {
            formdata.push({
              key: v.slice(0, eq),
              value: v.slice(eq + 1),
              enabled: true,
              description: '',
            })
          }
          break
        }
        case '-u':
        case '--user':
          user = v
          break
        default:
          break
      }
      continue
    }
    if (tk === '-G' || tk === '--get') {
      forceGet = true
      i++
      continue
    }
    if (tk.startsWith('-')) {
      // 其余旗标（-L/-s/-k/-v/-i 及合并短旗标等）对请求结构无影响，跳过
      i++
      continue
    }
    if (!url) url = tk
    i++
  }

  if (user && !headers.some(h => h.key.toLowerCase() === 'authorization')) {
    headers.push({
      key: 'Authorization',
      value: `Basic ${b64utf8(user)}`,
      enabled: true,
      description: '',
    })
  }

  if (!method) method = dataParts.length > 0 && !forceGet ? 'POST' : 'GET'

  // -G：data 拼接到 URL query
  if (forceGet && dataParts.length > 0 && url) {
    url += (url.includes('?') ? '&' : '?') + dataParts.join('&')
    dataParts.length = 0
  }

  // URL query 拆行（手动 split，兼容 {{var}} 占位符等非标准 URL）
  let base = url
  const q = url.indexOf('?')
  if (q >= 0) {
    base = url.slice(0, q)
    for (const pair of url.slice(q + 1).split('&')) {
      if (!pair) continue
      const eq = pair.indexOf('=')
      const k = eq >= 0 ? pair.slice(0, eq) : pair
      const v = eq >= 0 ? pair.slice(eq + 1) : ''
      query.push({ key: safeDecode(k), value: safeDecode(v), enabled: true, description: '' })
    }
  }

  let bodyMode: BodyConfig['mode'] = 'none'
  let raw = { lang: 'json' as 'json' | 'text', text: '' }
  if (formdata.length > 0) {
    bodyMode = 'formdata'
  } else if (dataParts.length > 0) {
    const text = dataParts.join('&')
    if (contentType.includes('json') || looksLikeJson(text)) {
      bodyMode = 'raw'
      raw = { lang: 'json', text }
    } else if (contentType.includes('x-www-form-urlencoded')) {
      bodyMode = 'urlencoded'
      for (const pair of text.split('&')) {
        if (!pair) continue
        const eq = pair.indexOf('=')
        urlencoded.push({
          key: safeDecode(eq >= 0 ? pair.slice(0, eq) : pair),
          value: safeDecode(eq >= 0 ? pair.slice(eq + 1) : ''),
          enabled: true,
          description: '',
        })
      }
    } else {
      bodyMode = 'raw'
      raw = { lang: 'text', text }
    }
  }

  return { method, url: base, headers, query, bodyMode, raw, urlencoded, formdata }
}

export function configFromCurl(p: ParsedCurl): RequestConfig {
  return {
    method: p.method,
    url: p.url,
    query: p.query,
    headers: p.headers,
    body: {
      mode: p.bodyMode,
      raw: p.raw,
      urlencoded: p.urlencoded,
      formdata: p.formdata,
    },
  }
}
