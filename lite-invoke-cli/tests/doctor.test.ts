/** doctor：集合文件体检（不发送请求）+ 报告形状（registry 走假服务）。 */
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { createServer, type Server } from 'node:http'
import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { doctor, inspectCollection } from '../src/doctor.js'

const cred = JSON.stringify({
  enabled: true, scope: 'collection',
  token: { enabled: true, jsonPath: 'data.token', headerName: 'Authorization', template: 'Bearer {{token}}' },
  cookies: { enabled: false },
})

describe('inspectCollection', () => {
  let dir: string
  beforeAll(() => {
    dir = mkdtempSync(join(tmpdir(), 'liteinvoke-doc-'))
  })

  const write = (name: string, obj: unknown) => {
    const f = join(dir, name)
    writeFileSync(f, typeof obj === 'string' ? obj : JSON.stringify(obj))
    return f
  }

  it('合法集合：请求数、凭证源数、不支持类型与空 URL 的提示', () => {
    const f = write('ok.json', {
      kind: 'liteinvoke-collection', version: 1, id: 'c1', name: 'demo', folders: [],
      requests: [
        { id: 'r1', name: 'login', type: 'http', sortOrder: 0, config: JSON.stringify({ method: 'POST', url: 'https://a.example/login' }), credentialConfig: cred },
        { id: 'r2', name: 'me', type: 'http', sortOrder: 1, config: JSON.stringify({ method: 'GET', url: 'https://a.example/me' }), credentialConfig: null },
        { id: 'r3', name: 'stream', type: 'sse', sortOrder: 2, config: JSON.stringify({ method: 'GET', url: 'https://a.example/s' }), credentialConfig: null },
        { id: 'r4', name: 'broken', type: 'http', sortOrder: 3, config: JSON.stringify({ method: 'GET', url: '' }), credentialConfig: null },
      ],
    })
    expect(inspectCollection(f)).toEqual({
      file: f, ok: true, name: 'demo', requests: 4, credentialSources: 1, unsupported: 1, emptyUrls: 1,
    })
  })

  it('不是集合 / 不是 JSON：ok=false 带 error', () => {
    expect(inspectCollection(write('other.json', { kind: 'postman' }))).toMatchObject({ ok: false })
    expect(inspectCollection(write('bad.json', 'not json'))).toMatchObject({ ok: false })
    expect(inspectCollection(join(dir, 'missing.json'))).toMatchObject({ ok: false })
  })
})

describe('doctor 报告', () => {
  let server: Server
  let registry: string
  beforeAll(async () => {
    server = createServer((_req, res) => {
      res.setHeader('content-type', 'application/json')
      res.end(JSON.stringify({ version: '99.0.0' }))
    })
    await new Promise<void>(r => server.listen(0, '127.0.0.1', () => r()))
    registry = `http://127.0.0.1:${(server.address() as { port: number }).port}`
  })
  afterAll(async () => {
    await new Promise<void>(r => server.close(() => r()))
  })

  it('带 registry：标出有新版', async () => {
    const r = await doctor(undefined, registry)
    expect(r).toMatchObject({ latest: '99.0.0', outdated: true })
    expect(r.node).toMatch(/^v\d+/)
    expect(r.collection).toBeUndefined()
  })

  it('registry 不可达：不抛错，latest 为空', async () => {
    const r = await doctor(undefined, 'http://127.0.0.1:1')
    expect(r).toMatchObject({ latest: '', outdated: false })
  })
})
