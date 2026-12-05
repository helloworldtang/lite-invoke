---
name: liteinvoke-api
description: 读取 LiteInvoke 集合中的接口定义（方法/URL/参数/请求体），并在需要时通过 liteinvoke-cli 实际发送请求获取真实响应。当用户提到 LiteInvoke 集合、要用集合里的接口、或要按接口定义写代码时使用。
---

# LiteInvoke 集合接口查询

帮助用户查阅和调用 LiteInvoke 集合中定义的 HTTP 接口。

## 使用流程

1. **列出接口清单**：运行 `node lite-invoke-plugins/claude/read-collection.mjs <collection.json>`，输出全部接口（名称/方法/URL）。
2. **查看单个接口详情**：`node lite-invoke-plugins/claude/read-collection.mjs <collection.json> <接口id或名称>`，输出完整定义（headers/body/参数）。
3. **实际调用（可选）**：`node lite-invoke-cli/dist/cli.js run <collection.json>` 运行整个集合并输出真实响应报告；单接口调用用 `curl` 按 read-collection 输出构造。

## 注意

- 集合 JSON 格式：`kind=liteinvoke-collection`，`requests[].config` 是请求配置 JSON 字符串（method/url/query/headers/body）。
- `credentialConfig` 非空的请求是登录凭证源；CLI `run` 会先执行凭证源、自动注入 token 到业务请求。
- 敏感信息：集合里可能含内网地址，输出时注意脱敏。
