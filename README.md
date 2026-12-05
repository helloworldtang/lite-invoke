<div align="center">

# LiteInvoke

**轻量、本地优先的 API 调度工具**

HTTP / SSE / gRPC 一元调用 · 登录凭证按范围自动注入 · 数据存本机

[![Release](https://img.shields.io/github/v/tag/helloworldtang/lite-invoke?label=版本)](https://github.com/helloworldtang/lite-invoke/releases)
![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![Build](https://img.shields.io/github/actions/workflow/status/helloworldtang/lite-invoke/release.yml?label=CI)](../../actions)

[下载页](https://liteinvoke.ai-as.cc/download) · [产品首页](https://liteinvoke.ai-as.cc)

</div>

---

## 为什么是 LiteInvoke

Postman 强大但臃肿且需要登录云；curl 高效但不好用。LiteInvoke 取中间态：**桌面级体验 + 本地数据 + 企业凭证场景开箱即用**。

- **凭证自动注入**：标记登录请求，token/Cookie 按文件夹、集合范围自动注入业务请求，多套登录互不干扰
- **三协议一元调用**：HTTP / SSE（支持 POST+Body 流式，LLM 场景）/ gRPC（粘贴 proto 即解析）
- **本地优先**：数据存本机 SQLite，凭证 AES-GCM 加密 + 系统钥匙串；云同步可选、默认关闭
- **Postman 无缝迁移**：Collection v2.1 JSON 整树导入/导出（含认证配置映射）
- **轻快**：系统 WebView 驱动，安装包约 20MB，常驻内存轻量

## 下载

访问 [下载页](https://liteinvoke.ai-as.cc/download)（自动识别系统），或到 [Releases](../../releases) 获取全平台安装包。

> macOS 首次打开：右键 → 打开（应用未签名）；Windows：SmartScreen 提示选「仍要运行」

## 项目结构（Monorepo，关注点分离）

| 目录 | 说明 | 技术栈 |
|---|---|---|
| [`lite-invoke-client`](lite-invoke-client) | 桌面客户端（主应用） | Tauri v2 + Vue 3.5 + TypeScript + Naive UI |
| [`lite-invoke-server`](lite-invoke-server) | 云同步后端 + 下载页（已上线） | Rust Axum + SQLite + JWKS 验签 |
| [`lite-invoke-cli`](lite-invoke-cli) | 命令行：无 GUI 运行集合/测试（开发中） | Node/TypeScript |
| [`lite-invoke-plugins`](lite-invoke-plugins) | 编码代理插件：集合接入 Claude 等（规划中） | Skill + 脚本 |

## 开发

客户端（需 Rust + Node 20+）：

```bash
cd lite-invoke-client
npm install
npm run tauri dev
```

同步服务（需 Rust，或 `cargo install cargo-zigbuild` 交叉编译）：

```bash
cd lite-invoke-server
cargo run                    # 127.0.0.1:8400
./deploy/release.sh          # 发版到服务器（见 deploy/DEPLOY.md）
```

CLI：

```bash
cd lite-invoke-cli && npm install && npm run build
node bin/liteinvoke.js run <collection.json>
```

## Roadmap

- [x] HTTP / SSE / gRPC 调用，凭证引擎（方案 A 范围注入），Postman 导入
- [x] 云同步 + 下载页 + 三平台 CI 构建
- [ ] 环境变量 `{{var}}`、Bulk Edit、拖拽进文件夹
- [ ] 集合级默认 Header、gRPC CA 证书、自动更新 + 签名分发
- [ ] CLI v0.1（运行集合）、Plugins（Claude 等）

## License

[MIT](LICENSE)
