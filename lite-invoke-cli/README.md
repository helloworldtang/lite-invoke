# liteinvoke-cli

> 无 GUI 运行 LiteInvoke 集合：请求顺序执行、结果报告、可接入 CI。对齐 Postman CLI 概念。

状态：**骨架已立，v0.1 开发中**。下载页的 `npm install -g liteinvoke-cli` 发布后可用。

## 规划命令（v0.1）

```bash
liteinvoke run <collection.json>     # 顺序执行集合内 HTTP 请求，输出报告表
liteinvoke login                     # AuthKeystone 设备码登录（token 用于凭证注入）
liteinvoke whoami                    # 当前登录身份
```

## v0.1 范围

- ✅ 集合 JSON 解析（与 lite-invoke-client 同格式：kind=liteinvoke-collection）
- ✅ HTTP 请求顺序执行（method/url/query/headers/body raw·urlencoded）
- ✅ 报告表：状态码着色、耗时、逐请求 pass/fail
- ✅ `--json` 机器可读输出（CI 用）
- ⬜ 凭证注入（对齐客户端方案 A：显式 > 祖先链 > 集合唯一）
- ⬜ SSE / gRPC 运行
- ⬜ npm 发包

## 与其他项目的关系

- 集合 JSON 格式与 `lite-invoke-client`（Tauri 桌面端）完全一致，桌面端导出即可被 CLI 运行
- 上传/拉取走 `lite-invoke-server` 的 `/v1/collections` API（同账号同数据）
- `lite-invoke-plugins`（编码代理插件）构建在 CLI 的集合读取能力之上
