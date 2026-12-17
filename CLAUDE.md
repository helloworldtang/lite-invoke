# LiteInvoke 项目指南

Monorepo 四件：`lite-invoke-client`（Tauri v2 桌面端）/ `lite-invoke-server`（Rust Axum 同步后端 + 官网静态页）/ `lite-invoke-cli`（npm CLI）/ `lite-invoke-plugins`（编码代理插件）。开发台账 `docs/台账.md`：每轮实验/发版后按「方案 → 结果 → 踩坑 → 思考 → 下一步」追加，最新在上。

## 发版流程（客户端三平台）

### 0. 版本号四处同步

发版前先把**四处** version 改到目标版本：`lite-invoke-client/src-tauri/tauri.conf.json`、`lite-invoke-client/src-tauri/Cargo.toml`（User-Agent 取此处的 CARGO_PKG_VERSION，漏 bump 则 UA 版本号漂移）、`lite-invoke-client/package.json`、`lite-invoke-cli/package.json`。

例外：CLI 可在两次客户端发版之间单独 patch 发 npm（如 0.2.5 加 bin 别名）；此时下一次客户端发版的版本号必须**不低于** CLI 当前版本，四处再对齐。首页 / 下载页的版本不用手改——首页取 `/v1/latest`（COS update.json 的同源代理），下载页随第 4 步换链接。

### 1. 质量门（全绿才打 tag）

```bash
cd lite-invoke-client/src-tauri && cargo test   # Rust 单测；必须看完整输出——--quiet|tail 会截掉 lib 测试块，误判 0 用例
cd lite-invoke-client && npm run build && npm test
cd lite-invoke-cli && npm run typecheck && npm test   # 测试含 docs.test.ts：文档/下载页里的 liteinvoke 示例必须真能跑
cd lite-invoke-server && cargo test && cargo clippy --all-targets -- -D warnings
```

CLI 测试里的护栏：`bin-alias`（双命令名契约）、`docs`（README / SKILL / 下载页示例对齐 cli.ts 真值）、`cli`（真进程冒烟：help 跟随调用名、--json 错误走 stdout、退出码）。加命令/选项先改 `src/cli.ts`，文档测试会自动跟着要求文档同步。

### 2. 打 tag 触发 CI

```bash
git tag -a vX.Y.Z -m "一句话说明" && git push origin vX.Y.Z
```

`.github/workflows/release.yml` 的 `build` job 四路并行（mac aarch64 / mac x64 交叉 / ubuntu / windows，只在 `v*` tag 上跑），tauri-action 自动创建 GitHub Release 并挂资产。等四路全绿并核对资产：

```bash
gh run watch <run-id> --exit-status
gh release view vX.Y.Z   # 应含：dmg×2 / msi / exe / deb / AppImage / rpm
```

个别 job 红先看日志：并行 job 同时写同一 Release 会撞 `get-a-release-asset Not Found`（资产其实已传上），或撞 GitHub 下载 504——都与代码无关。等整轮结束后用 job 级 rerun **逐个**重跑（run 进行中 rerun 会 403）：`gh api -X POST repos/helloworldtang/lite-invoke/actions/jobs/<job-id>/rerun`。重跑会重建二进制并重签 latest.json，**分发（COS / 盒子 / update.json）必须在四路全终态之后做**，否则副本与签名错配。

### 3. 安装包同步到 COS（国内主链路）

GitHub Release 国内无 VPN 大概率下载失败——**COS 才是用户下载主链路，GitHub 是第二分发点**。

```bash
export https_proxy=http://127.0.0.1:7897
gh release download vX.Y.Z -D /tmp/liteinvoke-assets   # 经本机代理拉包
unset https_proxy
# 逐个上传到项目专属桶（桶级 public-read，对象放桶根）——**9 件**：
# 7 个安装包（dmg×2 / msi / exe / deb / AppImage / rpm）+ 2 个 macOS 自动更新包（LiteInvoke_aarch64.app.tar.gz /
# LiteInvoke_x64.app.tar.gz）。mac 更新包没有版本号，漏传就是旧对象配新签名 → 用户端「signature verification failed」
for f in <9 个文件名>; do
  tccli cos upload --bucket liteinvoke-download-1255579731 \
    --local_path /tmp/liteinvoke-assets/$f --cos_key $f \
    --region ap-shanghai --profile exomind-sh
done
# 自动更新清单（latest.json 的 GitHub URL 换成 COS 直链后上传），脚本末尾会把清单里每个 URL
# 拉下来用 app 内置公钥真签真验一遍（verify_update_manifest.py），不过即 exit 1
bash lite-invoke-client/scripts/make-update-json.sh vX.Y.Z
# 每个安装包补 Content-Disposition 文件名（coscli 上传会写裸 attachment 无 filename，
# 浏览器只能生成 UUID 名导致 macOS 无法打开）：
python3 lite-invoke-client/scripts/cos_put_with_name.py \
  liteinvoke-download-1255579731.cos.ap-shanghai.myqcloud.com <对象key> <本地文件>
```

tccli cos 两个坑：进度条带 `\r`，不要 `tail -1` 后 grep Succeed（会假失败），要全量输出里 grep；参数名是下划线（`--cos_key`）。

**下载页主链是同源 `/dl/`**（server 从盒子本地盘直出，Content-Disposition 文件名正确、支持 Range 续传）：安装包除上 COS 外还要 scp 一份到盒子 `/opt/liteinvoke/data/dl/`，release.sh 只发二进制不带包。

**自动更新**：签名私钥在本机 `~/.tauri/liteinvoke.key`（空密码）+ GitHub Secrets（TAURI_SIGNING_PRIVATE_KEY[_PASSWORD]）；CI 用 Secrets 签名，`includeUpdaterJson` 产出 latest.json。更新端点 = COS `update.json`（稳定链接，每版重传）。macOS 构建未签名，自动更新仅 Windows/Linux 可用。

### 3b. CLI 发 npm（CI 做，本机不登录、不过 2FA）

npm 一个包**只能挂一条 trusted publisher**（官方限制），`liteinvoke-cli` 登记的是 `release.yml`——所以 CLI 发布也在 `release.yml` 里，一个文件管两种 tag：`v*` 发桌面端、`cli-v*` 发 CLI。表单里 **「Allow npm publish」必须勾**（不勾只允许 `npm stage publish`）。

```bash
# CLI 单独 patch
cd lite-invoke-cli && npm version patch --no-git-tag-version   # 默认打的 vX.Y.Z 会与桌面端 tag 撞名，关掉自动打 tag
cd .. && git commit -am "cli: …" && git tag -a cli-vX.Y.Z -m "cli: …" && git push origin main cli-vX.Y.Z

# 整版发版：版本号四处同步后，桌面端 tag 与 CLI tag 一起推
git push origin vX.Y.Z cli-vX.Y.Z
```

- 上传前 `scripts/preflight.mjs` 自检：tag↔版本一致、bin 不带 `./`（npm 会**静默剥掉**）、files 覆盖入口、tarball 真含入口、版本未被 registry 占用。本地：`npm run preflight`。
- 成功可见信号：GitHub Release（`--latest=false` 不抢桌面端 Latest 位，有邮件）+ Step Summary + 发布后轮询 registry（观测不闸门，超时只 warning）。
- 改了 `publish-cli` 段或 preflight 后，Actions 页面 dispatch「Release」勾 `cli_dry_run=true` 试跑（只自检与构建，别拿真版本试，403）。
- 兜底：仓库 secret `NPM_TOKEN`（granular、bypass 2FA、仅本包写）存在时工作流自动改走 token；用 `gh secret set NPM_TOKEN --body "<token>"`，**别裸 `gh secret set`**——Claude Code 的 `!` 没有交互 stdin，会存成空值。
- 历史坑：`actions/setup-node@v4` 没传 token 时会导出占位 `NODE_AUTH_TOKEN=XXXXX-…`，npm 拿它当 bearer 发出去，OIDC 发布必 404——发布流一律 `setup-node@v7`（只在显式提供时导出）。npm 表单里的 publisher 连接建好后**字段不能改**，要换工作流文件名只能删了重建。

### 3c. main 分支 CI

推 main / PR 自动跑 `.github/workflows/ci.yml` 四处质量门：server（cargo test + clippy -D warnings）/ client Rust（cargo test，先产前端 dist）/ 前端（vue-tsc + vite build + vitest）/ CLI（tsc --noEmit + vitest + preflight --skip-registry）。本地对应第 1 步。

### 4. 更新下载页并部署 server

`lite-invoke-server/static/download.html` 替换版本号与六条直链（mac Apple Silicon + Intel / Windows MSI + EXE / Linux deb + AppImage；rpm 引导去 GitHub Releases），然后：

```bash
bash lite-invoke-server/deploy/release.sh
```

### 5. 验收（无代理做，模拟真实用户）

```bash
curl -sI "https://liteinvoke.ai-as.cc/dl/<文件名>" | grep -iE 'HTTP|content-length|content-disposition'   # 200 + 文件名，字节与本地对账
curl -s -r 0-99 -o /dev/null -w '%{http_code}\n' "https://liteinvoke.ai-as.cc/dl/<文件名>"   # 206 = 断点续传在位（200 即回退）
curl -s https://liteinvoke.ai-as.cc/download | grep -c "/dl/LiteInvoke_<版本>"   # 线上页指向新包
```

## server 单独发版

```bash
bash lite-invoke-server/deploy/release.sh
```

musl 静态编译 → SSH 管道直传 `.new` → 原子 mv → systemd 重启 → 自检。凭证走 `lite-invoke-server/deploy/.env.local`（`SSHPASS` / `LITEINVOKE_ECS`；`*.local` 已 gitignore，**绝不入库**），命令行 export 可覆盖。

## 纪律

- 发布前敏感扫描：密钥 / 服务器 IP / 内网地址不进 git；台账与文档写 IP 用 `<SERVER-IP>` 脱敏。
- commit 不加 `Co-Authored-By`（全局规则）。
- 公开仓对外可见：PRD / 台账 / deploy 脚本按公开标准写，运维细节（地址、凭证）只留 `.env.local` 与本机记忆。
