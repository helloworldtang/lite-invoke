import { describe, expect, it } from 'vitest'
import { jsonPathGet, parseCredConfig, resolveInjection } from '../src/cred.js'

const credCfg = (scope: 'folder' | 'collection', folderId?: string) =>
  JSON.stringify({
    enabled: true, scope, folderId,
    token: { enabled: true, jsonPath: 'data.token', headerName: 'Authorization', template: 'Bearer {{token}}' },
    cookies: { enabled: false },
  })

const req = (id: string, folderId?: string, cred?: string, sourceId?: string) =>
  ({ id, folderId: folderId ?? null, name: id, type: 'http', config: '{}', credentialConfig: cred ?? null, credentialSourceId: sourceId ?? null })

describe('jsonPathGet', () => {
  const body = { data: { items: [{ token: 'T1' }], ok: true } }
  it('点号路径', () => expect(jsonPathGet(body, 'data.ok')).toBe('true')) // 布尔也字符串化（token 提取场景）
  it('数组下标', () => expect(jsonPathGet(body, 'data.items[0].token')).toBe('T1'))
  it('取不到返回 null', () => expect(jsonPathGet(body, 'data.x')).toBeNull())
})

describe('resolveInjection 方案A', () => {
  const collection = [
    req('login', 'f1', credCfg('folder', 'f1')),
    req('me', 'f1'),
    req('login2', credCfg('collection')),
  ]

  it('同文件夹业务请求命中 folder 源', () => {
    const captured = new Map([['login', 'T1']])
    const inj = resolveInjection(collection, 'me', captured)
    expect(inj).toEqual({ headerName: 'Authorization', headerValue: 'Bearer T1' })
  })

  it('凭证源不注入自己', () => {
    const captured = new Map([['login', 'T1']])
    expect(resolveInjection(collection, 'login', captured)).toBeNull()
  })

  it('源未捕获 token 返回 null', () => {
    expect(resolveInjection(collection, 'me', new Map())).toBeNull()
  })

  it('显式 credentialSourceId 优先', () => {
    const withExplicit = [req('login', 'f1', credCfg('folder', 'f1')), req('me', 'f1', undefined, 'login')]
    const captured = new Map([['login', 'T9']])
    expect(resolveInjection(withExplicit as typeof collection, 'me', captured)?.headerValue).toBe('Bearer T9')
  })
})

describe('parseCredConfig', () => {
  it('enabled=false 视为非凭证源', () => {
    expect(parseCredConfig(JSON.stringify({ enabled: false }))).toBeNull()
  })
})
