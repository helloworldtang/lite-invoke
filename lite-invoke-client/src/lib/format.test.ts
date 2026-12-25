import { describe, expect, it } from 'vitest'
import { fmtBytes, fmtMs } from './format'

describe('fmtBytes / fmtMs（Postman 式：两位小数，整数不带 .00）', () => {
  it('字节：<1KB 用 B，之上按 KB/MB 递进', () => {
    expect(fmtBytes(210)).toBe('210 B')
    expect(fmtBytes(5.21 * 1024)).toBe('5.21 KB')
    expect(fmtBytes(5 * 1024)).toBe('5 KB')
    expect(fmtBytes(1.5 * 1024 * 1024)).toBe('1.50 MB') // 只去 .00，其余保留两位
  })

  it('耗时：<1s 用 ms，之上用 s', () => {
    expect(fmtMs(6)).toBe('6 ms')
    expect(fmtMs(0.5)).toBe('0.50 ms') // Postman：只去 .00，其余保留两位
    expect(fmtMs(99.23)).toBe('99.23 ms')
    expect(fmtMs(2224)).toBe('2.22 s')
  })

  it('缺值显示 —', () => {
    expect(fmtBytes(undefined)).toBe('—')
    expect(fmtMs(null)).toBe('—')
  })
})
