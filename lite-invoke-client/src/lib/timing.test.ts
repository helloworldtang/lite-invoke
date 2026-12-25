import { describe, expect, it } from 'vitest'
import { buildTimingRows } from './timing'

describe('buildTimingRows（Postman Response Time 七阶段瀑布）', () => {
  it('固定七行、顺序固定，起点为前序累计，宽度按占比', () => {
    const rows = buildTimingRows({
      prepareMs: 10,
      socketMs: 5,
      dnsMs: null,
      tcpMs: 20,
      ttfbMs: 15,
      downloadMs: 50,
      processMs: 0,
      totalMs: 100,
    })
    expect(rows.map(r => r.label)).toEqual([
      'Prepare',
      'Socket Initialization',
      'DNS Lookup',
      'TCP Handshake',
      'Waiting (TTFB)',
      'Download',
      'Process',
    ])
    expect(rows[2].ms).toBeNull() // DNS 缓存 → Cache
    expect(rows[2].w).toBe(0)
    expect(rows[0].off).toBe(0)
    expect(rows[1].off).toBe(10)
    expect(rows[3].off).toBe(15) // 跳过 null 阶段
    expect(rows[5].off).toBe(50)
    expect(rows[5].w).toBe(50)
  })

  it('旧版 DTO 缺 socket/process 字段 → 该行按 Cache 处理，不报错', () => {
    const rows = buildTimingRows({ prepareMs: 1, dnsMs: null, tcpMs: null, ttfbMs: 9, downloadMs: null, totalMs: 10 })
    expect(rows[1].ms).toBeNull()
    expect(rows[6].ms).toBeNull()
    expect(rows[4].w).toBe(90)
  })

  it('负值 / 非数值视为未发生', () => {
    const rows = buildTimingRows({ prepareMs: -1, dnsMs: null, tcpMs: null, ttfbMs: 10, downloadMs: null, totalMs: 10 })
    expect(rows[0].ms).toBeNull()
  })
})
