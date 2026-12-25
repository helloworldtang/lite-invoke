import { describe, expect, it } from 'vitest'
import { fmtCookieExpiry, parseSetCookie, responseCookies } from './cookie'

describe('parseSetCookie', () => {
  it('只有 name=value：host-only、路径 /、会话 Cookie', () => {
    expect(parseSetCookie('sid=abc', 'api.example.com')).toEqual({
      name: 'sid',
      value: 'abc',
      domain: 'api.example.com',
      path: '/',
      expires: null,
      maxAge: null,
      httpOnly: false,
      secure: false,
      sameSite: null,
    })
  })

  it('全部属性：Domain / Path / Expires / Max-Age / HttpOnly / Secure / SameSite，属性名大小写不敏感', () => {
    const c = parseSetCookie(
      'theme=dark; Domain=.Example.com; Path=/api; Expires=Fri, 25 Dec 2027 00:00:00 GMT; Max-Age=3600; HTTPOnly; Secure; SameSite=Lax',
      'x.com',
    )
    expect(c).toMatchObject({ name: 'theme', value: 'dark', domain: '.example.com', path: '/api', httpOnly: true, secure: true, sameSite: 'Lax', maxAge: 3600 })
    expect(c!.expires!.getUTCFullYear()).toBe(2027)
  })

  it('值可为空、可含 =；首个片段无 = 或名字为空 → null', () => {
    expect(parseSetCookie('a=')).toMatchObject({ name: 'a', value: '' })
    expect(parseSetCookie('token=abc=def=ghi; Path=/')).toMatchObject({ name: 'token', value: 'abc=def=ghi' })
    expect(parseSetCookie('garbage')).toBeNull()
    expect(parseSetCookie('=novalue')).toBeNull()
  })

  it('非法 Expires / Max-Age 不炸，按未设处理', () => {
    const c = parseSetCookie('a=b; Expires=not-a-date; Max-Age=soon')
    expect(c!.expires).toBeNull()
    expect(c!.maxAge).toBeNull()
  })
})

describe('responseCookies', () => {
  const headers: [string, string][] = [
    ['Content-Type', 'text/event-stream'],
    ['Set-Cookie', 'JSESSIONID=1; Path=/; HttpOnly'],
    ['set-cookie', 'kv=2; Max-Age=60; Path=/api'],
    ['Set-Cookie', 'not-a-cookie'],
  ]

  it('按响应头顺序逐条收集（头名大小写不敏感），host-only 取请求主机（去端口）', () => {
    const list = responseCookies(headers, 'http://shop.example.com:8093/api/qa/ask/stream?q=1')
    expect(list.map(c => [c.name, c.domain, c.path])).toEqual([
      ['JSESSIONID', 'shop.example.com', '/'],
      ['kv', 'shop.example.com', '/api'],
    ])
  })

  it('没有 Set-Cookie → 空数组；URL 解析失败不炸', () => {
    expect(responseCookies([['Content-Type', 'application/json']], 'http://x/')).toEqual([])
    expect(responseCookies(headers, 'not a url').map(c => c.domain)).toEqual(['', ''])
  })

  it('过期列：Expires 优先，其次 Max-Age 秒数，都没有 = 会话', () => {
    const list = responseCookies(headers, 'http://x/')
    expect(fmtCookieExpiry(list[0])).toBe('会话')
    expect(fmtCookieExpiry(list[1])).toBe('60 秒后')
    const withExp = parseSetCookie('a=b; Expires=Fri, 25 Dec 2027 00:00:00 GMT')!
    expect(fmtCookieExpiry(withExp)).toContain('2027')
  })
})
