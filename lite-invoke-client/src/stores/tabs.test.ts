import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it } from 'vitest'
import { configFromCurl, parseCurl } from '../lib/curl'
import { defaultConfig, type RequestRecord } from '../types'
import { useTabsStore, type Tab } from './tabs'

function mkSaved(id: string): RequestRecord {
  return {
    id,
    collectionId: 'c-1',
    folderId: null,
    name: '新建请求',
    description: '',
    type: 'http',
    configJson: defaultConfig('http'),
    credentialJson: null,
    credentialSourceId: null,
    createdAt: 1,
    updatedAt: 1,
  }
}

function mkTab(id: string, saved: RequestRecord): Tab {
  return {
    requestId: id,
    saved,
    draftName: saved.name,
    draftConfig: JSON.parse(JSON.stringify(saved.configJson)),
    draftType: saved.type,
    draftCred: (saved.credentialJson as never) ?? null,
  }
}

describe('tabs.isDirty', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('全新未动过的请求不脏（空 KV 行不算修改）', () => {
    const store = useTabsStore()
    const saved = mkSaved('r-1')
    const draft = JSON.parse(JSON.stringify(saved.configJson)) as typeof saved.configJson
    // UI 侧 ensureTail 注入的空行
    ;(draft.query as unknown[]).push({ key: '', value: '', enabled: true, description: '' })
    const t = mkTab('r-1', saved)
    t.draftConfig = draft
    expect(store.isDirty(t)).toBe(false)
  })

  it('改了 URL 即脏', () => {
    const store = useTabsStore()
    const t = mkTab('r-1', mkSaved('r-1'))
    t.draftConfig = { ...t.draftConfig, url: 'http://x' }
    expect(store.isDirty(t)).toBe(true)
  })

  it('saved.configJson 是 reactive proxy 也不炸（structuredClone 回归守卫）', () => {
    const store = useTabsStore()
    const saved = mkSaved('r-1')
    // 模拟 pinia reactive 化后的 proxy：structuredClone 会抛 DataCloneError
    const proxied = new Proxy(saved.configJson, {})
    const t = mkTab('r-1', saved)
    t.saved = { ...saved, configJson: proxied }
    expect(() => store.isDirty(t)).not.toThrow()
    expect(store.isDirty(t)).toBe(false)
  })

  it('URL 栏粘贴 curl 自动填充后即脏：关闭要弹未保存确认', () => {
    const store = useTabsStore()
    const t = mkTab('r-1', mkSaved('r-1'))
    // RequestEditor.onUrlPaste 的实际写法：Object.assign(draftConfig, configFromCurl(...))
    Object.assign(t.draftConfig, configFromCurl(parseCurl('curl -X POST https://a.b/x -H "K: V" -d \'{"a":1}\'')))
    expect(store.isDirty(t)).toBe(true)
  })

  it('「导入 curl」创建的请求落库即保存态：不脏，关闭不弹', () => {
    const store = useTabsStore()
    const saved = mkSaved('r-1')
    saved.configJson = { ...defaultConfig('http'), ...configFromCurl(parseCurl('curl -X POST https://a.b/x -d \'{}\'')) }
    const t = mkTab('r-1', saved)
    expect(store.isDirty(t)).toBe(false)
  })
})
