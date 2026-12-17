/** 包身份：版本号与命令名——只认 package.json 与 argv，不手写（曾漂移到 0.1.0-alpha）。
 *  本模块无副作用，测试可直接 import（cli.ts 有顶层执行，不能被 import）。 */
import { createRequire } from 'node:module'
import * as path from 'node:path'

// dist/ 上一级即包根
const pkg = createRequire(import.meta.url)('../package.json') as { name: string; version: string }

export const PKG_NAME: string = pkg.name
export const VERSION: string = pkg.version

/** help/usage 跟随实际调用名：npm 为每个 bin 名建同名 shim（liteinvoke / liteinvoke-cli），
 *  argv[1] 的文件名就是用户敲的命令；经 node 直跑时文件名是 liteinvoke.js，去掉扩展名。 */
export function binName(argv1: string | undefined = process.argv[1]): string {
  const base = path.basename(argv1 ?? '').replace(/\.(c|m)?js$/, '')
  return base && base !== 'node' ? base : 'liteinvoke'
}
