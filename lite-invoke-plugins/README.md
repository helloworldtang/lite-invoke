# liteinvoke-plugins

> 把 LiteInvoke 集合加载进编码代理（Claude Code 等），让代理写 API 代码时直接引用真实接口定义。对齐 Postman plugins / agent skills 概念。

## 安装（Claude Code）

本仓根即插件市场，插件在 `lite-invoke-plugins/`：

```bash
claude plugin marketplace add helloworldtang/lite-invoke
claude plugin install liteinvoke@lite-invoke
```

装好后代理在用户提到 LiteInvoke 集合 / 接口调用时自动加载 `liteinvoke-api` skill。

## 插件内容

- `skills/liteinvoke-api/SKILL.md` + `read-collection.mjs`：读取集合 JSON，列出接口清单或输出单接口详情（方法 / URL / headers / body）
- 实际发送请求交给 `liteinvoke-cli`（`npm i -g liteinvoke-cli`），集合格式与桌面端完全一致

## 形态演进

| 形态 | 说明 | 状态 |
|---|---|---|
| Claude Code 插件（skill + 脚本） | 零基建，纯文件 | ✅ 已发布（本目录） |
| MCP Server | 把集合暴露为 MCP 资源/工具，任何支持 MCP 的代理可用 | 候选 |
| IDE 插件 | VSCode / JetBrains 侧栏 | 候选 |
