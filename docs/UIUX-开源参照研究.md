# UI/UX 开源参照研究（2026-12-05）

> 参照仓库（克隆于 `~/workspace/github/tools/`，仅研究不搬运代码）：
> - `hoppscotch/` — MIT，Vue 3（同栈）；前缀 `C/` = `packages/hoppscotch-common/src/components/`
> - `bruno/` — MIT，React；前缀 `S/R/P/` = `packages/bruno-app/src/components/{Sidebar/Collections,RequestPane,ResponsePane}/`
> - `insomnia/`（Apache 2.0）、`postman-collection/`（Apache 2.0，导出格式正源）
> - Postman 本体闭源，以用户截图为准。

## 两家共识（优先级最高的信号）

| 做法 | Hoppscotch 出处 | Bruno 出处 | LiteInvoke 现状 |
|---|---|---|---|
| KV 表末行空行自动追加 | `http/Parameters.vue` | `EditableTable/index.js` | ✅ 已做（KvTable ensureTail） |
| URL 栏粘贴 curl 自动导入 | `smart/EnvInput.vue` @paste | `RequestPane/QueryUrl/index.js` | ✅ 已做（onUrlPaste） |
| Send 发送中变 Cancel（按钮二态） | `http/Request.vue` | `QueryUrl/index.js` | ⬜ 阶段 B 实现 |
| method 按方法着色 | `helpers/rest/labelColoring.ts` CSS 变量 | `HttpMethodSelector` | ✅ 已做（METHOD_COLORS） |
| 树 hover 操作 + 右键复用同一菜单 | `collections/Collection.vue` tippy | hover 单 `⋯` + `handleContextMenu` 同 menuRef | ⚠️ 我们 hover 直出按钮（用户拍板保留），右键菜单语义需与 hover 一致 |
| 重命名 = 弹窗自动聚焦 + Enter 提交 | `EditRequest.vue` | `RenameCollectionItem/index.js` | ✅ 已做（NamePrompt） |
| 密度：正文 12–13px、tiny 10px、行高 1rem/1.6 | `assets/themes/base-themes.scss` token | 行高 1.6rem 树行 | ⚠️ 我们 13px，CSS token 待统一成变量 |

## 马上采纳（并入阶段 B / 小改）

1. **KV 表回写过滤空 key 行** + **删除行 Undo toast**（Hoppscotch `Parameters.vue`）；
2. **Params/Headers tab 计数徽标**（已启用数）+ 已填指示点（Hoppscotch tab `info`/`indicator`、Bruno 启用数上标）；
3. **Bulk Edit**：`key: value` 文本模式 ↔ 表格往返，禁用行 `# ` 前缀，往返保留 description（Hoppscotch YAML linter + Bruno `preserveMetadata`）；
4. **拖拽升级**：允许拖入文件夹（inside）；落点判定 文件夹 30%/70%、请求 50%（Bruno `determineCollectionItemDrop`）；**禁拖入自身/后代**（Rust `move_folder` 需做后代校验，`move_request` 已有范围校验）；
5. **Tab 脏点常显、hover 变 ×**（Bruno `GradientCloseButton`）——naive closable tabs 行为接近，核对即可；**关闭未保存三按钮确认**（Bruno `ConfirmRequestClose`：不保存(红)/取消/保存并关闭）；
6. **响应面板骨架**（B 的直接蓝图）：meta 条 = Status 按 2xx/4xx/5xx 着色 + Time ms + Size（title 显原始字节）；body 按 Content-Type 自动选渲染 lens（JSON/HTML/XML/Image…），Raw 兜底（Hoppscotch `lenses.ts`）；工具条 wrap/copy/download；**分栏比例持久化**（splitpanes 按 layoutId 存本地，Hoppscotch `PaneLayout.vue`）；
7. **编辑区字号 token**：正文 12–13px / 行高 1.6 / 微文案 10px，抽成 CSS 变量统一（Hoppscotch `base-themes.scss`）。

## P1（记录不排期）

- 树菜单单键快捷键（R/G/N/D/X…，Hoppscotch 菜单项）；多选批量操作（Bruno Cmd/Shift + BulkActionsMenu）；
- 预览 tab：单击开为预览（斜体），再点替换上一个预览，双击/编辑才固定（Bruno `slices/tabs.js`）；
- tab 右键菜单（Close Others / Close Saved / Revert Changes）；中键关 tab；
- URL 栏变量高亮与自动补全（历史前 10 + 环境变量，Hoppscotch `SmartEnvInput`，依赖 P1 环境变量功能）；
- 自定义 method（Add Custom，Bruno/Hoppscotch 都支持）；
- JSON 响应过滤（jq 式）+ outline 面板；列宽拖拽持久化（Bruno EditableTable）；
- 集合级 Inherited Headers（只读行 + 跳转来源，Bruno `RequestHeaders`）——对应 PRD P1 集合级默认 Header。

## 不采纳 / 暂缓

- Bruno 的集合=本地文件模型（我们是 SQLite 单仓，PRD 定死，不改）；
- Bruno「文件夹单击开 settings tab」（与 Postman 习惯不同）；
- Hoppscotch `select-none` 全局禁选文本（调试工具要能复制文案）。
