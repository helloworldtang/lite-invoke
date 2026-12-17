import { describe, expect, it } from 'vitest'
import { describeUpdaterError } from './updaterError'

describe('describeUpdaterError', () => {
  it('签名校验失败 → 指向安全软件/传输，并给手动安装出路，原文保留', () => {
    const m = describeUpdaterError(new Error('The signature verification failed'))
    expect(m).toContain('签名校验失败')
    expect(m).toContain('下载页')
    expect(m).toContain('The signature verification failed')
  })
  it('网络类错误 → 网络/代理提示', () => {
    expect(describeUpdaterError('error sending request for url (https://x)')).toContain('网络')
    expect(describeUpdaterError('operation timed out')).toContain('网络')
  })
  it('未知错误原样返回，不编造', () => {
    expect(describeUpdaterError('something odd')).toBe('something odd')
  })
})
