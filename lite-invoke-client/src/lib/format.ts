/** Postman 式数字格式：两位小数，整数值不带 .00（2.22 s / 5.21 KB / 5 KB / 0.50 ms） */
function trimZero(s: string): string {
  return s.replace(/\.00$/, '')
}

/** 字节数 → 可读大小：B / KB / MB / GB */
export function fmtBytes(n: number | null | undefined): string {
  if (n == null || !Number.isFinite(n) || n < 0) return '—'
  if (n < 1024) return `${n} B`
  const units = ['KB', 'MB', 'GB']
  let v = n / 1024
  let i = 0
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024
    i++
  }
  return `${trimZero(v.toFixed(2))} ${units[i]}`
}

/** 毫秒 → 可读耗时：不足 1 秒按毫秒，否则按秒（两位小数） */
export function fmtMs(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms)) return '—'
  if (ms < 1000) return `${trimZero(ms.toFixed(2))} ms`
  return `${trimZero((ms / 1000).toFixed(2))} s`
}
