# Postman 设计 Token（从本机安装包提取，2026-12-05）

> 来源：`/Applications/Postman.app/Contents/Resources/app.asar`（Electron，123MB）。
> 提取方法：`@electron/asar extract` → 主题不在静态 CSS（`requester.css` 是运行时由主题 JS 生成），
> 用 `/tmp/slice-tokens.js`（rspack chunk 静态切片 + 求值 shim）解出模块：
> - 色阶：`js/themes/base-global-tokens.js` / `platform-ui/aether-design-tokens/src/tokens.ts`（AETHER.S）
> - 语义/组件层：`theme-definitions/{light,dark}/{global,alias,component,themeConfig}.js`
> 仅提取数值做参照；不搬运 Postman 代码/资源。

## 色板（默认 Light）

| 色阶 | 10 | 20 | 30 | 40 | **50（主值）** | 60 | 70 |
|---|---|---|---|---|---|---|---|
| grey | #F9F9F9→ | #EDEDED→ | #E6E6E6 | #A6A6A6 | **#6B6B6B** | #3B3B3B | #303030（grey-00=#FFFFFF，05=#F9F9F9，10=#F2F2F2，20=#EDEDED，30=#E6E6E6，90=#212121） |
| orange（品牌） | #FFF0EA | #FFD2BF | #FFB294 | #FF9168 | **#FF6C37** | #ED5B2A | #D03E0A |
| blue（交互） | #E6EEFF | #C9DBFF | #9FC0FA(=blue-30) | #6FA0F4 | **#3A82E6** | #2F67CC | #2552AA |
| red | | | | | **#E14C3B** | #C23B2C | |
| green | | | | | **#3FB56E** | #2E9A5D | |
| yellow | | | | | **#F5BA1E** | | |
| pink / purple / teal | | | | | #D94E9D / #7E57C9 / #36B6AE | | |

- 内容色（默认 light 语义）：primary=grey-90 #212121，secondary=grey-50 #6B6B6B，tertiary=grey-40 #A6A6A6
- 背景层级：primary #FFFFFF，secondary #F9F9F9，tertiary #F2F2F2
- 焦点环：`0 0 0 1px #FFFFFF, 0 0 0 3px #ADCDFB`（blue-30）
- 弹层阴影：`0 16px 24px -8px rgba(107,107,107,0.24)`；小阴影 `0 2px 8px rgba(0,0,0,0.2)`
- 描边按钮：border rgba(0,0,0,.16)，hover .32，active .48
- 遮罩：rgba(26,26,26,0.6)

## 字体与排版

- 默认字体：`'Inter', system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, … sans-serif`
- 代码字体：`'IBMPlexMono', SFMono-Regular, Menlo, Monaco, Consolas, … monospace`
- 字号：xs 10 / s 11 / **m 12（正文）** / l 13 / xl 15 / xxl 18 / xxxl 21
- 行高：12 / 16 / 20 / **24** / 28 / 32 / 40
- 字重：400 / 500 / 600（无更粗的）

## 间距（8 档）

0 / **xxs 2 / xs 4 / s 6 / m 8 / l 12 / xl 16 / xxl 24 / xxxl 32 / xxxxl 48** px

## 圆角与描边

- 圆角：xs 2 / s 4 / **default 6** / m 8 / l 12 / xl 16 / pill 50vh
- 边框宽：**s 0.5px（hairline，精致感关键）** / default 1 / l 2 / xl 4

## 动效

- transition 0.2s ease-in-out

## 组件细节（component 层摘录）

- badge 圆角 9999px；tab 选中指示 6×6px 点；toast 宽 320px；容器宽 large 1224 / medium 984
- checkbox/switch/radio 选中态 border 透明（纯色填充）

## LiteInvoke 应用决策（2026-12-05 拍板）

| 项 | 决策 |
|---|---|
| 主 CTA 色 | **保持橙色 #FF6C37**（用户已拍板"色调 ok"；Postman 本尊 Send 其实是蓝，但其橙即品牌色，我们的橙色 CTA 等效其品牌用法） |
| 交互态（焦点环/checkbox/链接） | **改用 Postman 蓝 #3A82E6 + 焦点环 blue-30 #ADCDFB**——Postman 的"橙色只给品牌、蓝色给交互"是精致感的核心来源 |
| 正文字号 | 12px（text-size-m），tiny 10px，行高 1.6+ |
| 边框 | 自绘边框改 0.5px hairline |
| 圆角 | 输入/按钮 4~6px，URL 行 8px |
| 字体 | font-family 前置 Inter（未装则回退 SF）；打包 Inter 字体文件留 P1 |
