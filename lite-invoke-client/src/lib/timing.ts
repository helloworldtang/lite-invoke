import type { TimingDto } from '../types'

export type TimingKey = 'prepare' | 'socket' | 'dns' | 'tcp' | 'waiting' | 'download' | 'process'

export interface TimingRow {
  key: TimingKey
  label: string
  /** 阶段耗时（毫秒）；null = 未发生（缓存 / IP 直连），Postman 显示 Cache */
  ms: number | null
  /** 瀑布条起点与宽度（占总时长的百分比），起点 = 前序阶段累计 */
  off: number
  w: number
  /** 悬停补充说明 */
  hint?: string
}

/**
 * Postman Response Time 七阶段：Prepare → Socket Initialization → DNS Lookup → TCP Handshake
 * → Waiting (TTFB) → Download → Process。时间轴按各阶段顺序累加（总时长取各阶段之和）。
 */
export function buildTimingRows(t: TimingDto): TimingRow[] {
  const phases: Array<[TimingKey, string, number | null | undefined, string?]> = [
    ['prepare', 'Prepare', t.prepareMs, '组装请求：解析 URL、拼装请求头与请求体'],
    ['socket', 'Socket Initialization', t.socketMs, '初始化连接器（代理 / TLS 配置）'],
    ['dns', 'DNS Lookup', t.dnsMs],
    ['tcp', 'TCP Handshake', t.tcpMs],
    ['waiting', 'Waiting (TTFB)', t.ttfbMs, '等待首字节：含 TLS 握手与服务端处理'],
    ['download', 'Download', t.downloadMs],
    ['process', 'Process', t.processMs, '处理响应体（解码 / 截断）'],
  ]
  const total = phases.reduce((acc, p) => acc + (p[2] ?? 0), 0) || 1
  let cum = 0
  return phases.map(([key, label, v, hint]) => {
    const ms = typeof v === 'number' && Number.isFinite(v) && v >= 0 ? v : null
    const off = (cum / total) * 100
    cum += ms ?? 0
    return { key, label, ms, off, w: ms == null ? 0 : (ms / total) * 100, hint }
  })
}
