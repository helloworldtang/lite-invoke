# LiteInvoke PRD v2

> 修订：2026-12-05（v1 评审 + 二轮拍板固化）
> 状态：已拍板，待开发。阶段划分见 §11。

## 0. 修订说明（v1 → v2 变更点）

| 变更 | 原因 |
|---|---|
| 前端定为 Vue 3.5 + Naive UI | 用户六标准（省内存/快速/高效/UX/扩展性/跨平台）复判 |
| 保存模型定为显式保存 | Postman 用户肌肉记忆；v1 中 3.1.5 与 5.1 的矛盾就此消解 |
| 云端默认完全不激活 + 内置默认服务器地址 | 个人开发者开箱可用；企业可改地址私有部署 |
| 云端后端自建薄服务，鉴权复用 AuthKeystone（auth.ai-as.cc） | 不新造账号体系 |
| 凭证多源解析顺序定为方案 A | 同集合多登录（管理端/买家端）场景必须有唯一确定行为 |
| 新增导出：Postman v2.1 JSON + LiteInvoke JSON 备份（MVP） | 本地为主，用户随时可走；数据模型按导出兼容设计 |
| URL 改为单输入框（v1 是 Host+Path 拆分） | 为 P1 `{{baseUrl}}` 变量铺路；与 Postman/Bruno 一致 |
| SSE 复用完整 HTTP 编辑器 | 2026 主流 SSE 接口是 POST + JSON body（LLM 流式） |
| 新增 §10 云端契约与 auth 需求清单 | v1 完全没定义后端 |

## 1. 定位

基于 Tauri v2 的轻量、本地优先 API 调度工具。对标 Postman UX，解决 Postman 翻墙、Apifox 臃肿问题。核心亮点：**登录凭证按范围自动注入**，适配企业联调。

- 数据以本地 SQLite 为主，启动即用，无需任何账号；
- 云端同步是**可选 opt-in** 能力，默认完全不激活（不登录、不上传、不同步），入口不占显眼位置；
- 用户随时可把集合导出为 Postman v2.1 JSON（Apifox 可直接导入）或 LiteInvoke JSON 全量备份。

## 2. 技术栈（定版）

| 层 | 选型 |
|---|---|
| 框架 | Tauri v2（三平台：macOS / Windows / Linux） |
| 前端 | Vue 3.5+（`<script setup lang="ts">`）+ Vite + TypeScript |
| 状态 | Pinia |
| 组件 | Naive UI（Tree 拖拽 / DataTable 内联编辑 / Tabs / Split / 暗色主题） |
| 代码编辑器 | CodeMirror 6（vue-codemirror 包装） |
| HTTP | reqwest（rustls-tls、system-proxy、stream） |
| SSE | reqwest 流式 body + 自写帧解析状态机（处理跨 chunk 断行） |
| gRPC | tonic + prost + prost-reflect + protox（运行时编译 proto，不依赖 protoc）+ tonic-reflection |
| 本地存储 | rusqlite（bundled）+ rusqlite_migration。**不用 tauri-plugin-sql**（前端直写 SQL 破坏分层） |
| 取消 | tokio-util CancellationToken 注册表（HashMap<request_id>） |
| 流式推送 | `tauri::ipc::Channel`（按请求隔离，不用全局 event 防串台） |
| 凭证加密 | keyring（主密钥存 OS Keychain / Windows 凭据管理器 / Secret Service）+ AES-GCM 加密入 SQLite；Linux 无 Secret Service 时兜底为加密文件 |

## 3. 架构分层

```
前端 Vue（零网络、零 SQL）
   │ invoke(command)                ▲ Channel<T> 流式推送
   ▼                                │
Tauri command 薄层：参数校验、thiserror → {code, message}
──────────────────────────────────────────────
Rust 领域层
  http_client   sse_parser   grpc_client
  credential_resolver（纯函数）   curl_builder（纯函数）
  repo（rusqlite）   secret_box   cancel_registry
```

规则：所有 I/O（网络、SQLite、Keychain）只在 Rust 侧；前端只做表单状态与展示。

## 4. P0 功能需求

### 4.1 集合 & 文件夹管理

1. 集合：新建、重命名、删除（二次确认）；
2. 文件夹：集合内新建、重命名、删除、任意层级嵌套；
3. 请求项：集合/文件夹内新建（选类型 http/sse/grpc，可改）、重命名、删除；
4. 拖拽：同集合内同层级排序；跨文件夹移动 MVP 用右键「移动到…」（跨文件夹拖拽 P1）；
5. 按名称搜索请求（顶栏全局搜索，过滤树）；
6. 持久化：全部入 SQLite，启动自动加载；
7. 窗口状态恢复：重启恢复打开的标签页；
8. **兜底默认集合**：首次启动自动创建「默认集合」；侧栏「+」/ 空态可直接新建请求（落到选中位置 → 默认集合 → 自动建集合），**不强制先建集合**；
9. **一键新建**：集合 / 文件夹树节点 hover 出现「+」，单击即创建 HTTP 请求并打开（免右键、免命名）。

### 4.2 请求编辑器（显式保存模型）

1. **保存模型 = 显式保存（Postman 式）**：
   - Tab 未保存改动显示圆点标记；`Cmd/Ctrl+S` 保存；
   - 新请求「保存」= 创建；已保存请求「保存」= 更新，「另存为」= 生成副本；
   - 关闭带未保存改动的 tab、退出应用时弹确认；
2. Method（8 种，彩色标识，参考 Postman）+ 单行 URL 输入框（不拆 Host/Path，支持粘贴 curl 识别）+ Send 主按钮位；
3. Query 参数表、Header 表：key-value，均有启用/禁用开关；
4. Body：`none / raw(JSON·Text，语法高亮) / x-www-form-urlencoded / form-data(文本字段)`；
5. Content-Type 随 body 类型自动设置，用户显式设置过则不覆盖；
6. 发送控制：发送 / 取消 / 自定义超时（默认 30s，范围 1–600s）；
7. 重定向默认跟随（≤10 次），可关；
8. 响应面板：状态码、耗时（TTFB + 总耗时）、响应头、响应体；JSON 格式化 / 原始切换；响应体上限 10MB 截断提示；
9. 错误展示：连接失败、超时、证书错误、DNS 失败，明确区分；
10. 历史：全局最近 200 条，存请求快照 + 状态码 + 耗时（不存响应体），点击回填可重发。

### 4.3 凭证自动注入（核心亮点）

**凭证源请求**标记后携带 `credential_json`：

```json
{
  "scope": "folder | collection",
  "token": {
    "enabled": true,
    "jsonPath": "data.token",
    "headerName": "Authorization",
    "template": "Bearer {{token}}"
  },
  "cookies": { "enabled": true }
}
```

- `jsonPath`：点号路径 + 数组下标（如 `data.items[0].token`），不做完整 JSONPath；
- `headerName` 必须可配（企业里 X-Token / token / Authorization 都有）；
- 提取失败（HTTP 200 但 jsonPath 取不到，业务失败）→ **不更新旧凭证** + 提示；
- Cookie 维护独立 CookieJar，**额外按域名过滤**：只发给与登录请求同 host 的请求（防内网 Cookie 泄给集合里的第三方 API）；
- 凭证跨重启保留，UI 显示「获取于 xx 前」；
- 手动清除凭证 / 重新执行登录刷新。

**多源解析（方案 A，从上往下命中即停）**：

1. 请求 `credential_source_id` 显式指定 → 用它（编辑页下拉框，默认「自动」）；
2. 未指定 → 沿所在文件夹向根方向找 `scope=folder` 的源，用**最近**的那个；
3. 到根未命中 → 集合内 `scope=collection` 的源**恰好一个** → 用它；
4. 兜底：集合级源 ≥2 → **歧义，不注入**，黄条「多个候选，请在请求上手动指定」；命中源但无凭证 → **不注入**，黄条「请先执行登录请求」。

**注入规则**：Header 渲染 `template`；手写 Header 与注入 Header 同名 → 手动优先，UI 标注；凭证缺失不阻塞发送，仅黄条提示。

**可视化**：业务请求编辑页显示注入预览（绿点「将注入来自《登录-管理员》的凭证」/ 黄条 / 无）；凭证源请求显示「此请求是凭证源，作用于：xxx，凭证状态：有效/缺失」。前端调 `preview_injection` 取与发送时**同一个** resolver 结果，不维护第二套逻辑。

**边界**：凭证源请求自身可被其他源注入，但不注入自己。

### 4.4 SSE

- 复用完整 HTTP 编辑器（method/headers/body）+ 发起 SSE 长连接；
- 实时增量展示消息（event/data/id 逐条渲染，带时间戳）；手动关闭流；连接异常提示；
- 不自动重连；SSE 请求不受超时限制。

### 4.5 gRPC（一元）

- 加载 `.proto`（内容存进请求配置，随集合同步/导出，不存文件路径）或服务反射（失败回退 proto 导入）；
- protox 运行时编译（纯 Rust）；prost-reflect 做动态消息与 canonical Proto JSON 映射；
- 选择 Service + Method（树形选择器）；JSON 请求体输入，返回响应预览；
- Metadata KV 表（含启用开关）；
- 连接：明文(h2c) / TLS 切换；「跳过证书校验」同样作用于 gRPC；
- 转换错误友好提示（定位到字段）；
- 凭证注入同样作用于 gRPC metadata（Header 规则一致；Cookie 不适用于 gRPC）；
- MVP gRPC **不走代理**（tonic 无原生 HTTP 代理支持）。

### 4.6 基础辅助

1. 代理三选项（作用于 HTTP/SSE）：不用 / 系统代理 / 自定义地址；
2. 跳过 HTTPS 证书校验（HTTP/gRPC 通用）；
3. 复制为 curl：复制**实际发送**的请求（含注入后 Header/Cookie），设置可开脱敏；
4. **curl 识别导入**：URL 输入框直接粘贴 curl 自动解析填充（method/url/query/headers/body），侧栏「导入 curl」按钮粘贴后创建新请求；解析覆盖 `-X/-H/-d/--data-raw/-F/-u(Basic)/-G` 与行续接、单双引号、`$'...'` 转义（含单测）。

### 4.7 云端可选能力（默认关）

**原则**：默认完全不激活；未登录时界面无任何登录入口（顶栏/侧栏不放）；唯一入口 = 设置页「云端」区块 + 集合右键「上传到云端」。

1. 设置页「云端」区块：服务器地址（**内置默认值** `https://liteinvoke.ai-as.cc`，可改为企业私有部署地址）+ 账号密码登录（走 AuthKeystone password grant）；
2. 登录后：集合右键「上传到云端」/ 设置页「云端集合」列表拉取；
3. 未登录：上传入口置灰，点击轻提示「请先在设置中登录」（验收 5.7）；
4. 冲突：对比 `updated_at` 提示「保留本地 / 用云端覆盖」，用户手选，无自动合并；
5. **MVP 不做自动同步**（自动同步开关 UI 预留、默认关，行为 P1）；
6. 上传内容**剥离凭证值**（只传提取规则）与历史记录；敏感字段后端静态加密存储。

### 4.8 导出（本地兜底）

- 集合右键「导出」：
  1. **Postman Collection v2.1 JSON**（Apifox 支持直接导入该格式，一份文件两个工具可用）；
  2. **LiteInvoke JSON 全量备份**（含凭证规则与全部配置，不含凭证值）；
- 数据模型按 Postman v2.1 语义对齐设计（见 §9），映射近无损；
- P1：Apifox 原生项目格式导出、Postman/Apifox 导入。

## 5. P1（预留 UI 位，不强制开发）

多环境变量（`{{var}}` 渲染）｜导入（Postman/Apifox/JSON 备份）｜Apifox 原生导出｜独立 Cookie 面板｜集合级默认 Header｜跨文件夹拖拽｜请求注释｜响应样例保存｜自动同步｜自动更新（tauri-plugin-updater）。

## 6. P2（不做）

OpenAPI 设计、Mock、测试脚本、断言、压测、细粒度团队权限、AI 接口生成。

## 7. 数据模型

```sql
CREATE TABLE collections (
  id TEXT PRIMARY KEY,              -- uuid v4（对齐 Postman GUID）
  name TEXT NOT NULL,
  description TEXT DEFAULT '',      -- 预留：Postman description 映射
  remote_id TEXT, remote_updated_at INTEGER,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);
CREATE TABLE folders (
  id TEXT PRIMARY KEY,
  collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  parent_id TEXT REFERENCES folders(id) ON DELETE CASCADE,
  name TEXT NOT NULL, description TEXT DEFAULT '',
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);
CREATE TABLE requests (
  id TEXT PRIMARY KEY,
  collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  folder_id TEXT REFERENCES folders(id) ON DELETE SET NULL,
  name TEXT NOT NULL, description TEXT DEFAULT '',
  type TEXT NOT NULL DEFAULT 'http' CHECK (type IN ('http','sse','grpc')),
  sort_order INTEGER NOT NULL DEFAULT 0,
  config_json TEXT NOT NULL,        -- 结构见下
  credential_json TEXT,             -- 仅凭证源请求非空
  credential_source_id TEXT REFERENCES requests(id) ON DELETE SET NULL,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);
CREATE TABLE credentials (          -- 运行态，不上传
  source_request_id TEXT PRIMARY KEY REFERENCES requests(id) ON DELETE CASCADE,
  token_value_enc BLOB, cookies_enc BLOB,   -- AES-GCM
  obtained_at INTEGER, updated_at INTEGER
);
CREATE TABLE history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  request_id TEXT, snapshot_json TEXT NOT NULL,
  status_code INTEGER, duration_ms INTEGER, created_at INTEGER NOT NULL
);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
```

`config_json`（http/sse，字段语义对齐 Postman v2.1 以便导出映射）：

```json
{ "method": "POST", "url": "https://api.example.com/login",
  "query":    [{ "key": "", "value": "", "enabled": true, "description": "" }],
  "headers":  [{ "key": "", "value": "", "enabled": true, "description": "" }],
  "body": { "mode": "none|raw|urlencoded|formdata",
            "raw": { "lang": "json|text", "text": "" },
            "urlencoded": [{ "key": "", "value": "", "enabled": true }],
            "formdata":  [{ "key": "", "value": "", "type": "text", "enabled": true }] } }
```

`config_json`（grpc）：

```json
{ "endpoint": "localhost:50051", "tls": false,
  "proto": { "source": "inline", "content": "syntax = ...", "reflection": false },
  "service": "pkg.Greeter", "method": "SayHello",
  "metadata": [{ "key": "", "value": "", "enabled": true }],
  "bodyJson": "{}" }
```

## 8. 凭证解析器（纯函数，重点单测）

```
resolve(request, tree, sources, credentials, target_host) ->
  | Injected { headers, cookies, source }
  | Missing { source }        # 黄条：先执行登录
  | Ambiguous { candidates }  # 黄条：手动指定
  | None
步骤: 显式指定 > 文件夹祖先链(scope=folder, 最近优先) > 集合唯一(scope=collection)
      > 多候选=Ambiguous > 无源=None
注入: token→template 渲染到 headerName(手写同名跳过);
      cookies→同 host 过滤后拼 Cookie 头
```

## 9. 云端契约（E 阶段实现依据）

```
GET  {server}/v1/config        → { auth_base_url, auth_client_id, min_app_version }
POST {auth_base_url}/oauth/token  grant_type=password → { access_token, refresh_token, id_token, expires_in }
POST {auth_base_url}/oauth/token  grant_type=refresh_token（轮换）
POST {auth_base_url}/oauth/revoke  登出吊销 refresh_token
GET  {server}/v1/me            Bearer → { sub, preferred_username }
GET  {server}/v1/collections   → [{ id, name, updated_at }]
PUT  {server}/v1/collections/{id}  整包上传（剥凭证值/历史）→ { updated_at }
GET  {server}/v1/collections/{id}  → 集合全量
```

- 后端：薄服务（验 token + 集合存取），token 校验用 JWKS 本地验签 + `aud` 校验（`= liteinvoke` client_id），用户主键用 `sub`（个人场景，不要 `org_id`）；
- 服务器地址存 `settings`，默认 `https://liteinvoke.ai-as.cc`（E 阶段前部署）。

## 10. auth 侧需求清单（待用户协调）

| # | 需求 | 说明 |
|---|---|---|
| 1 | 注册公开客户端 `liteinvoke-desktop` | grant_types = `password` + `refresh_token`；scope = `openid profile email`；redirect_uri 预留 `http://127.0.0.1:*/callback`（将来切授权码流用） |
| 2 | **确认 password grant 允许公开客户端（无 client_secret）调用** | 若强制 secret：要么开洞，要么 LiteInvoke 改走授权码 + PKCE（桌面 loopback 回调，实现更重，作为 B 方案） |
| 3 | refresh_token 策略 | 轮换 + 桌面长有效期（建议 access 2~24h / refresh 30d） |
| 4 | 确认 `/oauth/revoke` 可吊销 refresh_token | 登出用 |
| 5 | 明确不需要自定义 scope | 个人场景，`sub + profile` 足够，不取 `org_id` |

## 11. 分阶段交付

| 阶段 | 内容 | 验收 |
|---|---|---|
| A 骨架 | Tauri 初始化（三平台可跑）+ SQLite 迁移 + 集合/文件夹/请求 CRUD + 树拖拽 + Tab（显式保存）+ 搜索 + 窗口恢复 | §12.1 |
| B HTTP | 编辑器 + 发送/取消/超时 + 响应面板 + 历史 + curl + 代理/证书 | §12.2 / §12.6 |
| C 凭证引擎 | 标记 + 提取 + resolver + 注入 + 可视化 + 清除/刷新 | §12.3 |
| D | SSE + gRPC | §12.4 / §12.5 |
| E 云端 | 待 §10 清单确认 + 后端部署 | §12.7 |

D 滑期不影响 A–C 主流程。每阶段结束更新 `docs/台账.md`（方案→结果→思考→下一步）。

## 12. 验收标准

### 12.1 集合与文件夹
新建集合/文件夹/请求；增删改后重启数据不丢失；重命名区分「保存新请求」「更新已有请求」；同层级拖拽排序生效。

### 12.2 HTTP
method/url/query/header/body 发送成功；超时/连接失败/证书错误有清晰区分提示；可取消进行中的请求；可复制实际发送的 curl。

### 12.3 凭证自动注入（重点）
标记登录请求发送后自动捕获 Cookie/Token；范围内请求自动携带；范围外不注入；手动清除后不再携带；页面可直观看到注入状态；同集合双登录场景（管理端/买家端）各注入各的；集合级双源时黄条提示歧义。

### 12.4 SSE
建立连接逐条展示；POST + JSON body 的 SSE 可用；手动关闭即终止。

### 12.5 gRPC
proto 导入或反射拿到服务方法；JSON 发送返回正常响应；格式错误有定位提示；metadata 生效。

### 12.6 代理 & 证书
代理三选项生效；关闭证书校验可访问自签名 HTTPS 服务（HTTP 与 gRPC）。

### 12.7 云端
默认未登录：界面无登录入口，上传入口置灰；登录后可上传/拉取；冲突时二选一；导出 Postman v2.1 JSON 可被 Postman 与 Apifox 正常导入。

### 12.8 整体体验
主链路：新建集合 → 登录请求标记凭证源 → 业务接口发送自动带凭证 → 查看响应，全链路跑通；发送→取消循环 100 次 fd/内存不增长；三平台 CI 构建通过，mac/win 人工走查通过。

## 13. 非功能需求

1. 启动：冷启动 < 1.5s（M 系 Mac 参考值）；
2. 稳定性：取消/关闭连接必须释放资源（Cancellation 令牌 + 丢弃 stream）；
3. 安全：凭证 AES-GCM 加密落盘，主密钥走 OS Keychain；上传剥凭证值；日志不打印敏感头；
4. 跨平台：第一天 CI 三平台构建（tauri-action matrix）；MVP 人工验收门只卡 mac/win，Linux「能跑、不保证像素级」；分发注意：mac 未签名触发 Gatekeeper（Developer ID + 公证或 `xattr -cr`），Windows SmartScreen 警告，Linux keyring 依赖 Secret Service（缺失走加密文件兜底）；
5. UX：**亮色主题为默认**，视觉参考 Postman——轻盈、精致、内敛（中性灰为主，唯一强调色用于 Send 等主操作）；中文界面；无多余弹窗。

## 14. 风险

| 风险 | 缓解 |
|---|---|
| auth password grant 对公开客户端不可用 | §10#2：切授权码 + PKCE（loopback 回调），契约不变，仅登录交互变 |
| 默认云端服务器未部署 | 地址是 settings 常量，E 阶段前部署；不阻塞 A–D |
| Linux WebKitGTK 渲染差异 | 不在 MVP 纠像素，验收门不卡 Linux |
| gRPC 动态消息 JSON 映射边界（well-known types / oneof / Any） | prost-reflect canonical 映射 + 边界用例测试 |
| mac 分发 Gatekeeper | MVP 阶段文档写 `xattr -cr`；正式分发前办签名公证 |
