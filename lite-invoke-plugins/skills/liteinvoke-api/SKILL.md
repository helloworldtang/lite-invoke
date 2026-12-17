---
name: liteinvoke-api
description: 读取 LiteInvoke 集合中的接口定义（方法/URL/参数/请求体），并在需要时通过 liteinvoke-cli 实际发送请求获取真实响应。当用户提到 LiteInvoke 集合、要用集合里的接口、或要按接口定义写代码时使用。
---

# LiteInvoke 集合接口查询

帮助用户查阅和调用 LiteInvoke 集合中定义的 HTTP 接口。集合 JSON 由 LiteInvoke 桌面端导出（`kind=liteinvoke-collection`）。

脚本 `read-collection.mjs` 与本文件同目录，零依赖，Node ≥ 18。

## 使用流程

1. **列出接口清单**：`node read-collection.mjs <collection.json>`，输出全部接口（方法 / URL / 名称 / id）。
2. **查看单个接口详情**：`node read-collection.mjs <collection.json> <接口id或名称关键字>`，输出完整定义（headers / body / 参数）。
3. **实际调用（可选）**：装了 CLI（`npm i -g liteinvoke-cli`）后 `liteinvoke run <collection.json>` 运行整个集合并输出真实响应报告——凭证源先执行、token 自动注入业务请求；单接口调用按第 2 步的输出用 `curl` 构造。

## 注意

- 集合格式：`kind=liteinvoke-collection`，`requests[].config` 是请求配置 JSON 字符串（method / url / query / headers / body）。
- `credentialConfig` 非空的请求是登录凭证源；CLI `run` 会先执行凭证源、自动注入 token。
- 敏感信息：集合里可能含内网地址，输出时注意脱敏。
