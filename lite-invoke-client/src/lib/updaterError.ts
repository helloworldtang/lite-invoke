/**
 * 把 updater 插件的英文错误翻成可操作的中文提示；原文附在后面便于反馈。
 * 12-17 用户点「重启并升级」只见「The signature verification failed」，不知道该干什么。
 */
export function describeUpdaterError(e: unknown): string {
  const raw = String(e)
  const s = raw.toLowerCase()
  let hint = ''
  if (s.includes('signature verification failed')) {
    hint = '安装包签名校验失败：下载的文件可能被安全软件篡改/隔离，或传输不完整。请到下载页手动下载安装包覆盖安装；反复出现时先把安全软件对 LiteInvoke 临时放行'
  } else if (s.includes('error sending request') || s.includes('network') || s.includes('dns') || s.includes('timed out') || s.includes('timeout')) {
    hint = '网络问题：检查或下载更新失败，请检查网络/代理后重试，或到下载页手动下载'
  } else if (s.includes('permission denied') || s.includes('os error 5') || s.includes('os error 32') || s.includes('os error 13')) {
    hint = '安装包无法写入或被占用：关闭可能占用安装文件的程序（安全软件/另一个安装器）后再试，或到下载页手动安装'
  } else if (s.includes('not found') || s.includes('404')) {
    hint = '更新文件尚未就位：稍后再试，或到下载页手动下载'
  }
  return hint ? `${hint}（原始错误：${raw}）` : raw
}
