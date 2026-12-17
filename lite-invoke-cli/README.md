# liteinvoke-cli

> 无 GUI 运行 [LiteInvoke](https://liteinvoke.ai-as.cc/) 集合：顺序执行 HTTP 请求、输出结果报告、可接入 CI。用法对齐 Postman 的集合运行器。

## 安装

```bash
npm install -g liteinvoke-cli
```

安装后的命令是 `liteinvoke`（包名是 `liteinvoke-cli`，0.2.5 起两个名字都能用）。Node ≥ 18，零运行时依赖。

## 用法

```bash
liteinvoke run <collection.json>          # 顺序执行集合内 HTTP 请求，输出报告
liteinvoke run <collection.json> --json   # 机器可读输出（CI 用）
liteinvoke doctor [collection.json]       # 环境自检：版本 / 有无新版 / 集合文件能否解析
liteinvoke --version
```

有请求失败时进程退出码为 1，可直接做 CI 门禁；`--json` 下错误也走 stdout 的 `{"error": …}`，脚本只读 stdout 即可。`doctor` 带 `--json` 输出机器可读报告，集合文件解析不过退出码 1。

命令会每天最多一次查 npm 有无新版，有则在 stderr 提示一行；`LITEINVOKE_SKIP_UPDATE_CHECK=1` 可关。请求头默认带 `User-Agent: liteinvoke-cli/<版本>`（集合里手设的 UA 优先）。

## 集合文件从哪来

在 LiteInvoke 桌面端导出集合 JSON（`kind=liteinvoke-collection`）。桌面端与 CLI 共用同一格式，桌面端里配好的请求、文件夹、凭证源原样可用。

## 能做什么

- 顺序执行集合内全部 HTTP 请求（method / url / query / headers / body raw·urlencoded）
- **凭证自动注入**（与桌面端同一套解析规则）：标记为凭证源的登录请求先执行，响应里的 token 按点号路径（如 `data.token`、`items[0].token`）提取，再按「显式指定 > 文件夹祖先链 > 集合唯一」注入到业务请求的头；手动设置的同名头优先
- 报告：逐请求 ✓/✗ + 状态码 + 耗时，末行通过数；`--json` 输出完整结果数组
- 暂不支持 SSE / gRPC 请求（会在报告中标记为失败，不中断其余请求）

## 与其他项目的关系

- 集合 JSON 格式与 [lite-invoke-client](https://github.com/helloworldtang/lite-invoke)（Tauri 桌面端）完全一致
- 编码代理插件 `lite-invoke-plugins`（Claude Code 插件市场）基于同一集合格式读取接口定义

## 许可

MIT
