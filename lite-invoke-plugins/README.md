# liteinvoke-plugins

> 把 LiteInvoke 集合加载进编码代理（Claude 等），让代理写 API 代码时直接引用真实接口定义。对齐 Postman plugins/agent skills 概念。

状态：**规划中**。载体与格式设计完成后启动，依赖 liteinvoke-cli 的集合读取逻辑先行。

## 规划形态（候选，未定）

| 形态 | 说明 | 优先级 |
|---|---|---|
| Claude Code Skill | SKILL.md + 辅助脚本：读取集合 JSON，按接口名返回方法/URL/参数/示例 | 高（零基建，纯文件） |
| MCP Server | 把集合暴露为 MCP 资源/工具，任何支持 MCP 的代理可用 | 中（基建量大） |
| IDE 插件 | VSCode/JetBrains 侧栏 | 低 |

## v0.1 草图（Claude Skill）

```
lite-invoke-plugins/
└── claude/
    └── SKILL.md          # 触发词：用户提到 LiteInvoke 集合/接口调用时
    └── read-collection   # 脚本：解析集合 JSON → 输出接口清单/单接口详情
```

## 依赖

- 集合 JSON 格式（lite-invoke-client 同款）→ 已稳定
- liteinvoke-cli 的运行能力（可选：代理可直接让 CLI 发请求拿真实响应）

## 参考

- Postman Plugins（agent skills 概念对齐）
- 本仓 `lite-invoke-cli`（运行器）
