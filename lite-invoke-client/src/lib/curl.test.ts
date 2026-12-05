import { describe, expect, it } from 'vitest'
import { parseCurl, tokenizeShell } from './curl'

describe('tokenizeShell', () => {
  it('处理行续接与引号', () => {
    const tokens = tokenizeShell([
      "curl -X POST 'https://a.b/x' \\",
      "  -H 'K: V'",
    ].join('\n'))
    expect(tokens).toEqual(['curl', '-X', 'POST', 'https://a.b/x', '-H', 'K: V'])
  })

  it('处理 $\'...\' 转义', () => {
    expect(tokenizeShell("curl -d $'a\\nb'")).toEqual(['curl', '-d', 'a\nb'])
  })
})

describe('parseCurl', () => {
  it('GET + query 拆行', () => {
    const p = parseCurl('curl https://api.example.com/v1/users?page=2&size=20')
    expect(p.method).toBe('GET')
    expect(p.url).toBe('https://api.example.com/v1/users')
    expect(p.query).toEqual([
      { key: 'page', value: '2', enabled: true, description: '' },
      { key: 'size', value: '20', enabled: true, description: '' },
    ])
    expect(p.bodyMode).toBe('none')
  })

  it('POST JSON：-X、Content-Type、-d 原样保留', () => {
    const body = '{"username":"u","password":"p"}'
    const p = parseCurl(
      `curl -X POST 'https://a.b/api/login' -H 'Content-Type: application/json' -d '${body}'`,
    )
    expect(p.method).toBe('POST')
    expect(p.bodyMode).toBe('raw')
    expect(p.raw).toEqual({ lang: 'json', text: body })
    expect(p.headers).toContainEqual({
      key: 'Content-Type',
      value: 'application/json',
      enabled: true,
      description: '',
    })
  })

  it('多个 -d 用 & 连接且默认 POST', () => {
    const p = parseCurl(`curl 'https://a.b/x' -d 'a=1' --data 'b=2'`)
    expect(p.method).toBe('POST')
    expect(p.raw.text).toBe('a=1&b=2')
    expect(p.raw.lang).toBe('text')
  })

  it('-u 生成 Basic Authorization', () => {
    const p = parseCurl(`curl -u user:pass https://a.b/`)
    const auth = p.headers.find(h => h.key === 'Authorization')
    expect(auth?.value).toBe(`Basic ${btoa('user:pass')}`)
  })

  it('行续接 + 双引号', () => {
    const p = parseCurl([
      'curl -X PUT "https://a.b/x" \\',
      '  -H "X-Flag: 1"',
    ].join('\n'))
    expect(p.method).toBe('PUT')
    expect(p.headers).toContainEqual({
      key: 'X-Flag',
      value: '1',
      enabled: true,
      description: '',
    })
  })

  it('-F 转 formdata', () => {
    const p = parseCurl(`curl -F 'name=a' -F 'file=@/tmp/x.png' https://a.b/up`)
    expect(p.bodyMode).toBe('formdata')
    expect(p.formdata).toEqual([
      { key: 'name', value: 'a', enabled: true, description: '' },
      { key: 'file', value: '@/tmp/x.png', enabled: true, description: '' },
    ])
  })

  it('-G 把 data 变 query', () => {
    const p = parseCurl(`curl -G 'https://a.b/search' --data 'q=x' --data 'n=3'`)
    expect(p.method).toBe('GET')
    expect(p.query).toEqual([
      { key: 'q', value: 'x', enabled: true, description: '' },
      { key: 'n', value: '3', enabled: true, description: '' },
    ])
    expect(p.bodyMode).toBe('none')
  })

  it('x-www-form-urlencoded 拆表', () => {
    const p = parseCurl(
      `curl -X POST https://a.b/oauth -H 'Content-Type: application/x-www-form-urlencoded' -d 'grant_type=client_credentials&scope=read'`,
    )
    expect(p.bodyMode).toBe('urlencoded')
    expect(p.urlencoded).toEqual([
      { key: 'grant_type', value: 'client_credentials', enabled: true, description: '' },
      { key: 'scope', value: 'read', enabled: true, description: '' },
    ])
  })
})
