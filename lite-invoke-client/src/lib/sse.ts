import type { SseEvent } from '../types'

/**
 * 把完整的 SSE 流文本解析成事件序列。
 * 用于 HTTP 响应里拿到 text/event-stream 原文的场景（专用 SSE 请求类型的流由后端逐条推送，无需此解析）。
 * 按 SSE 规范：空行分隔事件；字段 event / id / data，多行 data 以 \n 拼接；`:` 开头为注释（心跳）。
 */
export function parseSseText(text: string): SseEvent[] {
  const out: SseEvent[] = []
  const body = text.replace(/^\uFEFF/, '')
  if (!body.trim()) return out
  for (const block of body.split(/\r?\n\r?\n/)) {
    let event: string | null = null
    let id: string | null = null
    const dataLines: string[] = []
    let hasData = false
    for (const line of block.split(/\r?\n/)) {
      if (!line || line.startsWith(':')) continue
      const ci = line.indexOf(':')
      const field = ci === -1 ? line : line.slice(0, ci)
      let value = ci === -1 ? '' : line.slice(ci + 1)
      if (value.startsWith(' ')) value = value.slice(1)
      if (field === 'event') event = value
      else if (field === 'id') id = value
      else if (field === 'data') {
        hasData = true
        dataLines.push(value)
      }
    }
    if (!hasData) continue // 无 data 的事件（纯注释块等）没有可展示内容
    out.push({ type: 'event', event, id, data: dataLines.join('\n') })
  }
  return out
}
