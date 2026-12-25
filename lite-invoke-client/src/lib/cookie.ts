/** 响应 Set-Cookie 解析出的 Cookie（Postman 响应区 Cookies tab 数据源） */
export interface ResponseCookie {
  name: string
  value: string
  /** 无 Domain 属性时为 host-only，取请求主机 */
  domain: string
  path: string
  /** Expires 的绝对时间；未设为 null（会话 Cookie） */
  expires: Date | null
  maxAge: number | null
  httpOnly: boolean
  secure: boolean
  sameSite: string | null
}

/**
 * 解析一条 Set-Cookie（RFC 6265 §4.1）：首个 name=value 对是 Cookie 本体，其余 ; 片段是属性。
 * 值可以为空、可以含 =；首个片段没有 = 或名字为空 → 不是合法 Cookie，返回 null。
 */
export function parseSetCookie(header: string, requestHost = ''): ResponseCookie | null {
  const parts = header.split(';')
  const first = parts.shift()?.trim() ?? ''
  const eq = first.indexOf('=')
  if (eq <= 0) return null
  const name = first.slice(0, eq).trim()
  const value = first.slice(eq + 1).trim()
  if (!name) return null
  const cookie: ResponseCookie = {
    name,
    value,
    domain: requestHost,
    path: '/',
    expires: null,
    maxAge: null,
    httpOnly: false,
    secure: false,
    sameSite: null,
  }
  for (const raw of parts) {
    const attr = raw.trim()
    const i = attr.indexOf('=')
    const k = (i === -1 ? attr : attr.slice(0, i)).trim().toLowerCase()
    const v = i === -1 ? '' : attr.slice(i + 1).trim()
    switch (k) {
      case 'domain':
        if (v) cookie.domain = v.toLowerCase()
        break
      case 'path':
        if (v) cookie.path = v
        break
      case 'expires': {
        const d = new Date(v)
        cookie.expires = Number.isNaN(d.getTime()) ? null : d
        break
      }
      case 'max-age': {
        const n = Number.parseInt(v, 10)
        cookie.maxAge = Number.isNaN(n) ? null : n
        break
      }
      case 'httponly':
        cookie.httpOnly = true
        break
      case 'secure':
        cookie.secure = true
        break
      case 'samesite':
        cookie.sameSite = v || null
        break
    }
  }
  return cookie
}

/** 从响应头收集全部 Set-Cookie（同名多张逐条保留）；host-only Cookie 的域取请求主机 */
export function responseCookies(headers: [string, string][], requestUrl = ''): ResponseCookie[] {
  let host = ''
  try {
    host = requestUrl ? new URL(requestUrl).hostname : ''
  } catch {
    host = ''
  }
  const out: ResponseCookie[] = []
  for (const [k, v] of headers) {
    if (k.toLowerCase() !== 'set-cookie') continue
    const c = parseSetCookie(v, host)
    if (c) out.push(c)
  }
  return out
}

/** 过期列文案：Expires 优先，其次 Max-Age，都没有 = 会话 Cookie */
export function fmtCookieExpiry(c: ResponseCookie): string {
  if (c.expires) return c.expires.toLocaleString('zh-CN', { hour12: false })
  if (c.maxAge != null) return `${c.maxAge} 秒后`
  return '会话'
}
