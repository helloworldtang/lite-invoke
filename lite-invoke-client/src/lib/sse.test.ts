import { describe, expect, it } from 'vitest'
import { parseSseText } from './sse'

describe('parseSseText', () => {
  it('基础解析：event + data', () => {
    const evs = parseSseText('event: delta\ndata: {"v":1}\n\n')
    expect(evs).toHaveLength(1)
    expect(evs[0]).toEqual({ type: 'event', event: 'delta', id: null, data: '{"v":1}' })
  })

  it('省略 event 字段时为 null（message 事件）', () => {
    const evs = parseSseText('data: hello\n\n')
    expect(evs).toHaveLength(1)
    expect(evs[0].event).toBeNull()
    expect(evs[0].data).toBe('hello')
  })

  it('多行 data 以 \\n 拼接；data: 后无空格也解析', () => {
    const evs = parseSseText('data: line1\ndata:line2\n\n')
    expect(evs[0].data).toBe('line1\nline2')
  })

  it('CRLF 换行与 BOM 头', () => {
    const evs = parseSseText('\uFEFFevent: a\r\ndata: 1\r\n\r\nevent: b\r\ndata: 2\r\n\r\n')
    expect(evs).toHaveLength(2)
    expect(evs.map(e => e.event)).toEqual(['a', 'b'])
  })

  it('注释行（心跳）与未知字段（retry）忽略', () => {
    const evs = parseSseText(': ping\nretry: 3000\ndata: x\n\n')
    expect(evs).toHaveLength(1)
    expect(evs[0].data).toBe('x')
  })

  it('纯注释块（无 data）不产出事件', () => {
    expect(parseSseText(': keep-alive\n\n')).toHaveLength(0)
  })

  it('流被截断时最后一个不完整块也解析', () => {
    const evs = parseSseText('event: delta\ndata: 1\n\nevent: delta\ndata: 2')
    expect(evs).toHaveLength(2)
    expect(evs[1].data).toBe('2')
  })

  it('id 字段捕获；流结束分隔符产生空尾块不产出', () => {
    const evs = parseSseText('id: 42\nevent: done\ndata: \n\n')
    expect(evs).toHaveLength(1)
    expect(evs[0].id).toBe('42')
    expect(evs[0].data).toBe('')
  })

  it('空文本与纯空白返回空数组', () => {
    expect(parseSseText('')).toHaveLength(0)
    expect(parseSseText('   \n  ')).toHaveLength(0)
  })
})
