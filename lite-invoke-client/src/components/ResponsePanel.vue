<script setup lang="ts">
import { ArrowDownOutline, ArrowUpOutline, TimeOutline } from '@vicons/ionicons5'
import { json } from '@codemirror/lang-json'
import { html } from '@codemirror/lang-html'
import { xml } from '@codemirror/lang-xml'
import { yaml } from '@codemirror/lang-yaml'
import { basicSetup, EditorView } from 'codemirror'
import { syntaxHighlighting } from '@codemirror/language'
import { NDropdown, NEmpty, NIcon, NPopover, NTag } from 'naive-ui'
import { computed, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { Codemirror } from 'vue-codemirror'
import SseTimeline from './SseTimeline.vue'
import { pmHighlight } from '../lib/cmTheme'
import { fmtCookieExpiry, responseCookies } from '../lib/cookie'
import { fmtBytes, fmtMs } from '../lib/format'
import { parseSseText } from '../lib/sse'
import { buildTimingRows } from '../lib/timing'
import { useHoverPin } from '../composables/hoverPin'
import { uiMessage } from '../composables/ui'
import { useTabsStore } from '../stores/tabs'
import type { HistoryEntry, RequestType, SseEvent } from '../types'

const props = defineProps<{ requestId: string; reqType: RequestType }>()
const tabs = useTabsStore()

const resp = computed(() => tabs.responseOf(props.requestId))
const sse = computed(() => (props.reqType === 'sse' ? tabs.sseOf(props.requestId) : null))
const grpc = computed(() => tabs.grpcOf(props.requestId))
const activePane = ref('body')

/* ---------- 状态色（Postman 规则：2xx 绿 / 3xx 蓝 / 4xx 5xx 红） ---------- */
function statusColor(status: number | null): string {
  if (!status) return '#6b7280'
  if (status < 300) return '#3fb56e'
  if (status < 400) return '#3a82e6'
  return '#e14c3b'
}

function statusBg(status: number | null): string {
  const c = statusColor(status)
  return c + '1a' // 10% 透明底
}

function fmtTs(ts: number): string {
  return new Date(ts).toLocaleTimeString('zh-CN', { hour12: false })
}

const ctShort = computed(() => {
  const ct = resp.value.dto?.contentType ?? ''
  return ct.split(';')[0].trim()
})

/* ---------- Response Time / Size 弹层（Postman 式：悬停即出，点击钉住，一次只开一个） ---------- */

const timing = computed(() => resp.value.dto?.timing ?? null)
const timingRows = computed(() => (timing.value ? buildTimingRows(timing.value) : []))
const timingPin = useHoverPin()
const sizePin = useHoverPin()

function onTimingEnter() {
  sizePin.close()
  timingPin.enter()
}

function onSizeEnter() {
  timingPin.close()
  sizePin.enter()
}

/** Size 弹层数据齐全（旧版 DTO 无头字节数时退回纯体大小文本） */
const hasSizeDetail = computed(
  () =>
    resp.value.dto?.responseHeadersSize != null &&
    resp.value.dto?.requestHeadersSize != null &&
    resp.value.dto?.requestBodySize != null,
)
/** 响应总大小 = 响应头 + 体（Postman 口径） */
const responseSize = computed(() => {
  const d = resp.value.dto
  if (!d) return 0
  return d.bodySize + (hasSizeDetail.value ? (d.responseHeadersSize ?? 0) : 0)
})
const requestSize = computed(() => {
  const d = resp.value.dto
  return (d?.requestHeadersSize ?? 0) + (d?.requestBodySize ?? 0)
})

/* ---------- Cookies tab：解析响应 Set-Cookie（Postman 响应区 Cookies） ---------- */
const requestUrl = computed(() =>
  String(tabs.tabs.find(x => x.requestId === props.requestId)?.draftConfig.url ?? ''),
)
const cookies = computed(() => responseCookies(resp.value.dto?.headers ?? [], requestUrl.value))

/* ---------- SSE 响应体：text/event-stream → 事件时间线（Postman 式） ----------
 * 流式事件优先（后端逐条推送，带时间戳）；无流事件时解析响应原文兜底（历史回看等场景） */
const liveSse = computed(() => (props.reqType === 'http' ? tabs.sseOf(props.requestId) : null))
const isSseBody = computed(() => ctShort.value.includes('event-stream'))
const sseRawMode = ref(false)
const httpSseEvents = computed<SseEvent[]>(() => {
  const streamed = liveSse.value?.events ?? []
  if (streamed.length) return streamed
  return isSseBody.value ? parseSseText(resp.value.dto?.bodyText ?? '') : []
})
const showSseBody = computed(() => httpSseEvents.value.length > 0 || isSseBody.value)

// 重新发送后回到事件流视图（Raw 只是当次查看偏好），并收起上一个响应的弹层
watch(
  () => [props.requestId, resp.value.dto],
  () => {
    sseRawMode.value = false
    timingPin.close()
    sizePin.close()
  },
)

/* ---------- 预览（HTML 沙箱渲染 / 图片 data URL） ---------- */
const isHtmlPreview = computed(() => ctShort.value.includes('html'))
const isImagePreview = computed(() => ctShort.value.startsWith('image/') && !ctShort.value.includes('svg'))
const isSvgPreview = computed(() => ctShort.value.includes('svg+xml'))
const canPreview = computed(() => isHtmlPreview.value || isImagePreview.value || isSvgPreview.value)
const imageSrc = computed(() => {
  const b64 = (resp.value.dto as unknown as { bodyBase64?: string | null } | null)?.bodyBase64
  if (!b64) return ''
  return `data:${ctShort.value};base64,${b64}`
})
const svgSrc = computed(() => {
  const text = resp.value.dto?.bodyText ?? ''
  return `data:${ctShort.value};base64,${btoa(unescape(encodeURIComponent(text)))}`
})

/* ---------- 响应体：JSON 自动美化 ---------- */
const viewMode = ref<'pretty' | 'raw'>('pretty')

const isJson = computed(() => {
  const ct = ctShort.value
  if (ct.includes('json')) return true
  const t = (resp.value.dto?.bodyText ?? '').trim()
  if (!t) return false
  return t.startsWith('{') || t.startsWith('[')
})

const prettyBody = computed(() => {
  const text = resp.value.dto?.bodyText ?? ''
  if (!isJson.value || text.length > 1_000_000) return text
  try {
    return JSON.stringify(JSON.parse(text), null, 2)
  } catch {
    return text
  }
})

/* 响应体：CodeMirror 只读（行号蓝 + Postman 配色见 lib/cmTheme） */
type RespFormat = 'json' | 'xml' | 'html' | 'yaml' | 'raw' | 'hex' | 'base64'
const FORMAT_OPTIONS = [
  { label: 'JSON', key: 'json' },
  { label: 'XML', key: 'xml' },
  { label: 'HTML', key: 'html' },
  { label: 'YAML', key: 'yaml' },
  { type: 'divider', key: 'd1' },
  { label: 'Raw', key: 'raw' },
  { label: 'Hex', key: 'hex' },
  { label: 'Base64', key: 'base64' },
]

function detectFormat(): RespFormat {
  const ct = ctShort.value
  if (ct.includes('json')) return 'json'
  if (ct.includes('xml')) return 'xml'
  if (ct.includes('html')) return 'html'
  if (ct.includes('yaml')) return 'yaml'
  return 'raw'
}

const respFormat = ref<RespFormat | null>(null)
const activeFormat = computed<RespFormat>(() => respFormat.value ?? detectFormat())

const bodyExtensions = computed(() => {
  const exts = [basicSetup, EditorView.lineWrapping, EditorView.editable.of(false), syntaxHighlighting(pmHighlight)]
  const f = activeFormat.value
  if (f === 'json' && isJson.value) exts.push(json())
  else if (f === 'xml') exts.push(xml())
  else if (f === 'html') exts.push(html())
  else if (f === 'yaml') exts.push(yaml())
  return exts
})

const toHex = (s: string) =>
  Array.from(new TextEncoder().encode(s)).map(b => b.toString(16).padStart(2, '0')).join(' ')
const toB64 = (s: string) => {
  try {
    return btoa(String.fromCharCode(...new TextEncoder().encode(s)))
  } catch {
    return s
  }
}

const displayBody = computed(() => {
  const text = viewMode.value === 'pretty' ? prettyBody.value : (resp.value.dto?.bodyText ?? '')
  if (activeFormat.value === 'hex') return toHex(text)
  if (activeFormat.value === 'base64') return toB64(text)
  return text
})

function onFormatSelect(key: string) {
  respFormat.value = key as RespFormat
}

/* ---------- 历史 ---------- */
function copyBody() {
  void window.navigator.clipboard.writeText(displayBody.value)
}

/** 另存响应（Postman Save Response；SSE 场景存原始流文本），文件名取 URL 末段 */
async function saveBody(): Promise<void> {
  const dto = resp.value.dto
  if (!dto) return
  try {
    const { save } = await import('@tauri-apps/plugin-dialog')
    const url = String(tabs.tabs.find(x => x.requestId === props.requestId)?.draftConfig.url ?? '')
    const seg = url.split('?')[0].split('/').filter(Boolean).pop() ?? ''
    const path = await save({ defaultPath: `${seg || 'response'}.txt` })
    if (!path) return
    await invoke('save_text_file', { path, contents: dto.bodyText })
    uiMessage().success(`已保存：${path}`)
  } catch (e) {
    uiMessage().error(String(e))
  }
}

function copyGrpc() {
  void window.navigator.clipboard.writeText(grpc.value?.result?.bodyJson ?? '')
}

const history = ref<HistoryEntry[]>([])

async function loadHistory() {
  try {
    history.value = await invoke<HistoryEntry[]>('get_history', {
      requestId: props.requestId,
      limit: 20,
    })
  } catch {
    history.value = []
  }
}

watch(
  () => [props.requestId, resp.value.dto],
  () => void loadHistory(),
  { immediate: true },
)
</script>

<template>
  <div class="resp-panel">
    <!-- gRPC 一元调用视图 -->
    <template v-if="reqType === 'grpc'">
      <template v-if="grpc.loading">
        <div class="resp-empty"><span class="loading-dot" /> 调用中…</div>
      </template>
      <template v-else-if="grpc.result">
        <div class="resp-meta">
          <span
            class="resp-status"
            :style="{
              color: grpc.result.ok ? '#3fb56e' : '#e14c3b',
              background: grpc.result.ok ? '#3fb56e1a' : '#e14c3b1a',
            }"
          >
            {{ grpc.result.ok ? 'OK' : `${grpc.result.grpcStatusName} (${grpc.result.grpcStatus})` }}
          </span>
          <span class="resp-meta-item">耗时 {{ fmtMs(grpc.result.timeMs) }}</span>
        </div>
        <div v-if="grpc.result.error" class="resp-banner error">{{ grpc.result.error }}</div>
        <div v-if="grpc.result.cancelled" class="resp-banner cancelled">已取消</div>
        <div class="resp-tabs-row">
          <button class="resp-tab active">响应体</button>
          <button class="resp-tab">Metadata ({{ grpc.result.metadata.length }})</button>
        </div>
        <div class="resp-body-wrap">
          <div class="resp-toolbar">
            <span class="resp-toolbar-spacer" />
            <button class="resp-view-btn" @click="copyGrpc">复制</button>
          </div>
          <pre class="resp-body">{{ grpc.result.bodyJson || '（空）' }}</pre>
        </div>
      </template>
      <template v-else>
        <div class="resp-empty">
          填写 endpoint → 粘贴 proto → 解析服务 → 选择 Method → 点击 <b>Send</b>
        </div>
      </template>
    </template>

    <!-- SSE 流式视图（Postman 式事件时间线） -->
    <template v-else-if="reqType === 'sse' && sse">
      <div class="resp-meta">
        <span
          class="resp-status"
          :style="{
            color: sse.connected ? '#3fb56e' : sse.opening ? '#d97706' : '#6b7280',
            background: sse.connected ? '#3fb56e1a' : sse.opening ? '#d977061a' : '#6b72801a',
          }"
        >
          {{ sse.connected ? '已连接' : sse.opening ? '连接中…' : sse.doneReason ? '已结束' : '未连接' }}
        </span>
        <span class="resp-meta-item">收到 {{ sse.events.length }} 条</span>
        <span class="resp-toolbar-spacer" />
        <button class="resp-view-btn" @click="sse.events = []">清空</button>
      </div>
      <SseTimeline v-if="sse.events.length" :events="sse.events" />
      <div v-else class="resp-empty">
        {{ sse.opening ? '连接中…' : '点击 Send 建立 SSE 连接（支持 POST + Body 的流式接口）' }}
      </div>
    </template>

    <!-- HTTP 响应视图 -->
    <template v-else-if="resp.loading">
      <!-- SSE 端点：流进行中时间线实时逐条出（Postman 同款） -->
      <template v-if="liveSse && liveSse.events.length">
        <div class="resp-meta">
          <span class="resp-status" style="color: #d97706; background: #d977061a">接收中…</span>
          <span class="resp-meta-item">已收 {{ liveSse.events.length }} 条</span>
        </div>
        <SseTimeline :events="liveSse.events" />
      </template>
      <div v-else class="resp-empty">
        <span class="loading-dot" /> 发送中…（长按 Send 可取消）
      </div>
    </template>
    <template v-else-if="resp.dto">
      <!-- meta 条 -->
      <div class="resp-meta">
        <span
          v-if="resp.dto.status"
          class="resp-status"
          :style="{ color: statusColor(resp.dto.status), background: statusBg(resp.dto.status) }"
        >
          {{ resp.dto.status }} {{ resp.dto.statusText }}
        </span>

        <!-- 耗时：悬停即出 Response Time 七阶段瀑布，点击钉住（Postman 同款） -->
        <n-popover
          v-if="timing"
          trigger="manual"
          :show="timingPin.show.value"
          placement="bottom-start"
          raw
          :show-arrow="false"
          @clickoutside="timingPin.clickoutside"
        >
          <template #trigger>
            <button
              class="resp-meta-item clickable"
              :class="{ on: timingPin.show.value }"
              title="Response Time：分阶段耗时"
              @mouseenter="onTimingEnter"
              @mouseleave="timingPin.leave"
              @click="timingPin.click"
            >
              <n-icon :size="12" style="vertical-align: -1px"><TimeOutline /></n-icon>
              耗时 {{ fmtMs(timing.totalMs) }}
            </button>
          </template>
          <div class="pm-pop pm-pop-timing" @mouseenter="timingPin.enter" @mouseleave="timingPin.leave">
            <div class="pm-pop-head">
              <span class="pm-pop-title">
                <n-icon :size="16"><TimeOutline /></n-icon>
                Response Time
              </span>
              <b>{{ fmtMs(timing.totalMs) }}</b>
            </div>
            <div
              v-for="r in timingRows"
              :key="r.key"
              class="pm-timing-row"
              :class="{ none: r.ms == null }"
            >
              <span class="pm-timing-label" :title="r.hint">{{ r.label }}</span>
              <div class="pm-timing-track">
                <div
                  v-if="r.ms != null"
                  class="pm-timing-bar"
                  :class="r.key"
                  :style="{ marginLeft: r.off + '%', width: Math.max(r.w, 0.4) + '%' }"
                />
              </div>
              <span class="pm-timing-ms">{{ r.ms == null ? 'Cache' : fmtMs(r.ms) }}</span>
            </div>
          </div>
        </n-popover>
        <span v-else class="resp-meta-item">耗时 {{ fmtMs(resp.dto.timeMs) }}</span>

        <!-- 大小：悬停即出 Response Size / Request Size 拆分（Postman 同款） -->
        <n-popover
          v-if="hasSizeDetail"
          trigger="manual"
          :show="sizePin.show.value"
          placement="bottom-start"
          raw
          :show-arrow="false"
          @clickoutside="sizePin.clickoutside"
        >
          <template #trigger>
            <button
              class="resp-meta-item clickable"
              :class="{ on: sizePin.show.value }"
              title="Response Size / Request Size：头与体分别统计"
              @mouseenter="onSizeEnter"
              @mouseleave="sizePin.leave"
              @click="sizePin.click"
            >
              大小 {{ fmtBytes(responseSize) }}
            </button>
          </template>
          <div class="pm-pop pm-pop-size" @mouseenter="sizePin.enter" @mouseleave="sizePin.leave">
            <div class="pm-pop-head">
              <span class="pm-pop-title">
                <n-icon :size="16" color="#3a82e6"><ArrowDownOutline /></n-icon>
                Response Size
              </span>
              <b>{{ fmtBytes(responseSize) }}</b>
            </div>
            <div class="pm-size-row">
              <span class="pm-size-label">Headers</span>
              <span class="pm-size-val">{{ fmtBytes(resp.dto.responseHeadersSize) }}</span>
            </div>
            <div class="pm-size-row">
              <span class="pm-size-label">Body</span>
              <span class="pm-size-val">{{ fmtBytes(resp.dto.bodySize) }}</span>
            </div>
            <div class="pm-pop-divider" />
            <div class="pm-pop-head">
              <span class="pm-pop-title">
                <n-icon :size="16" color="#ff6c37"><ArrowUpOutline /></n-icon>
                Request Size
              </span>
              <b>{{ fmtBytes(requestSize) }}</b>
            </div>
            <div class="pm-size-row">
              <span class="pm-size-label">Headers</span>
              <span class="pm-size-val">{{ fmtBytes(resp.dto.requestHeadersSize) }}</span>
            </div>
            <div class="pm-size-row">
              <span class="pm-size-label">Body</span>
              <span class="pm-size-val">{{ fmtBytes(resp.dto.requestBodySize) }}</span>
            </div>
          </div>
        </n-popover>
        <span v-else class="resp-meta-item">大小 {{ fmtBytes(resp.dto.bodySize) }}</span>

        <span v-if="ctShort" class="resp-meta-item">{{ ctShort }}</span>
        <span v-if="resp.dto.bodyTruncated" class="resp-warn">响应体超过 10MB，已截断展示</span>
      </div>
      <div v-if="resp.dto.injection && resp.dto.injection.kind === 'plan'" class="inj-line ok">
        ✅ 已自动注入凭证：{{ resp.dto.injection.sourceName }}
        <span v-if="resp.dto.injection.headerName" class="inj-detail">
          （{{ resp.dto.injection.headerName }}{{ resp.dto.injection.cookieApplied ? ' + Cookie' : '' }}）
        </span>
      </div>
      <div
        v-else-if="
          resp.dto.injection &&
          (resp.dto.injection.kind === 'missing' || resp.dto.injection.kind === 'ambiguous')
        "
        class="inj-line warn"
      >
        ⚠️ 未注入凭证：{{ resp.dto.injection.reason }}
      </div>
      <div v-if="resp.dto.credentialNotice" class="inj-line cred">{{ resp.dto.credentialNotice }}</div>
      <div v-if="resp.dto.cancelled" class="resp-banner cancelled">已取消</div>
      <div v-else-if="resp.dto.error" class="resp-banner error">发送失败：{{ resp.dto.error }}</div>

      <!-- 自制 tab 行：绕开 naive pane 高度链，滚动容器直接可控 -->
      <div class="resp-tabs-row">
        <button class="resp-tab" :class="{ active: activePane === 'body' }" @click="activePane = 'body'">
          响应体
        </button>
        <button
          v-if="canPreview"
          class="resp-tab"
          :class="{ active: activePane === 'preview' }"
          @click="activePane = 'preview'"
        >
          预览
        </button>
        <button class="resp-tab" :class="{ active: activePane === 'cookies' }" @click="activePane = 'cookies'">
          Cookies{{ cookies.length ? ` (${cookies.length})` : '' }}
        </button>
        <button class="resp-tab" :class="{ active: activePane === 'headers' }" @click="activePane = 'headers'">
          Headers ({{ resp.dto.headers.length }})
        </button>
        <button class="resp-tab" :class="{ active: activePane === 'history' }" @click="activePane = 'history'">
          历史 ({{ history.length }})
        </button>
      </div>

      <div v-if="activePane === 'preview'" class="resp-preview">
        <iframe
          v-if="isHtmlPreview"
          sandbox=""
          :srcdoc="resp.dto.bodyText"
          class="preview-frame"
          title="响应预览"
        />
        <img v-else-if="isImagePreview && imageSrc" :src="imageSrc" class="preview-img" alt="响应图片" />
        <img v-else-if="isSvgPreview && svgSrc" :src="svgSrc" class="preview-img" alt="响应 SVG" />
        <div v-else class="resp-empty">该类型暂不支持预览</div>
      </div>

      <div v-if="activePane === 'body'" class="resp-body-wrap">
        <div class="resp-toolbar">
          <!-- SSE 响应体：默认事件时间线，可切 Raw 看原文（取消等无原文场景只留时间线） -->
          <template v-if="showSseBody">
            <button class="resp-view-btn" :class="{ active: !sseRawMode }" @click="sseRawMode = false">
              事件流
            </button>
            <button
              v-if="resp.dto?.bodyText"
              class="resp-view-btn"
              :class="{ active: sseRawMode }"
              @click="sseRawMode = true"
            >
              Raw
            </button>
          </template>
          <n-dropdown v-else :options="FORMAT_OPTIONS" size="small" trigger="click" @select="onFormatSelect">
            <button class="resp-view-btn fmt-btn">
              <span class="fmt-brace">{ }</span> {{ activeFormat.toUpperCase() }} ▾
            </button>
          </n-dropdown>
          <span class="resp-toolbar-spacer" />
          <button v-if="resp.dto?.bodyText" class="resp-view-btn" @click="saveBody">保存</button>
          <button class="resp-view-btn" @click="copyBody">复制</button>
        </div>
        <SseTimeline v-if="showSseBody && !sseRawMode" :events="httpSseEvents" />
        <div v-else class="resp-body-cm">
          <Codemirror
            :model-value="displayBody"
            :extensions="bodyExtensions"
            :style="{ height: '100%' }"
          />
        </div>
      </div>
      <!-- Cookies：本次响应 Set-Cookie 解析（Postman 响应区 Cookies tab） -->
      <div v-else-if="activePane === 'cookies'" class="resp-scroll">
        <div v-if="cookies.length" class="resp-cookies">
          <div class="resp-cookie-row resp-cookie-head">
            <span>名称</span>
            <span>值</span>
            <span>域</span>
            <span>路径</span>
            <span>过期</span>
            <span>HttpOnly</span>
            <span>Secure</span>
            <span>SameSite</span>
          </div>
          <div v-for="(c, i) in cookies" :key="`${c.name}-${i}`" class="resp-cookie-row">
            <span class="resp-cookie-name">{{ c.name }}</span>
            <span class="resp-cookie-val">{{ c.value || '（空）' }}</span>
            <span>{{ c.domain || '—' }}</span>
            <span>{{ c.path }}</span>
            <span>{{ fmtCookieExpiry(c) }}</span>
            <span :class="c.httpOnly ? 'on' : 'off'">{{ c.httpOnly ? '✓' : '—' }}</span>
            <span :class="c.secure ? 'on' : 'off'">{{ c.secure ? '✓' : '—' }}</span>
            <span>{{ c.sameSite ?? '—' }}</span>
          </div>
        </div>
        <div v-else class="resp-empty">本次响应没有设置 Cookie（无 Set-Cookie 头）</div>
      </div>
      <div v-else-if="activePane === 'headers'" class="resp-scroll">
        <div class="resp-headers">
          <div v-for="(h, i) in resp.dto.headers" :key="i" class="resp-header-row">
            <span class="resp-header-key">{{ h[0] }}</span>
            <span class="resp-header-val">{{ h[1] }}</span>
          </div>
        </div>
      </div>
      <div v-else class="resp-scroll">
        <div v-if="history.length" class="resp-history">
          <div v-for="h in history" :key="h.id" class="resp-history-row">
            <span class="resp-history-ts">{{ fmtTs(h.createdAt) }}</span>
            <n-tag
              v-if="h.statusCode"
              size="tiny"
              :bordered="false"
              :style="{ color: statusColor(h.statusCode), background: statusBg(h.statusCode) }"
            >
              {{ h.statusCode }}
            </n-tag>
            <span v-else class="resp-history-err">失败</span>
            <span class="resp-history-ms">{{ fmtMs(h.durationMs) }}</span>
          </div>
        </div>
        <n-empty v-else description="还没有历史记录" size="small" style="margin-top: 32px" />
      </div>
    </template>
    <template v-else>
      <div class="resp-empty">点击 <b>Send</b> 发送请求，响应将显示在这里</div>
    </template>
  </div>
</template>

<style scoped>
.resp-panel {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  border-top: 0.5px solid #e5e7eb;
  padding-top: 10px;
  margin-top: 4px;
}

.resp-empty {
  color: #9ca3af;
  font-size: 12px;
  padding: 24px 0;
  text-align: center;
}

.loading-dot {
  display: inline-block;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: #ff6c37;
  margin-right: 6px;
  animation: pulse 0.8s ease-in-out infinite alternate;
}

@keyframes pulse {
  from {
    opacity: 0.3;
  }
  to {
    opacity: 1;
  }
}

.resp-meta {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}

.resp-status {
  font-weight: 700;
  font-size: 12px;
  padding: 2px 8px;
  border-radius: 4px;
}

.resp-meta-item {
  color: #6b7280;
  font-size: 12px;
}

.resp-warn {
  color: #d97706;
  font-size: 12px;
}

.resp-banner {
  margin-top: 8px;
  font-size: 12px;
  padding: 6px 10px;
  border-radius: 4px;
}

.resp-banner.error {
  background: #fef2f2;
  color: #dc2626;
  border: 0.5px solid #fecaca;
}

.resp-banner.cancelled {
  background: #fffbeb;
  color: #d97706;
  border: 0.5px solid #fde68a;
}

/* 自制 tab 行 + 直接容器：高度链不经过 naive pane，滚动完全可控 */
.resp-tabs-row {
  display: flex;
  align-items: center;
  gap: 4px;
  margin-top: 4px;
  border-bottom: 0.5px solid #f2f2f2;
}

.resp-tab {
  border: none;
  background: transparent;
  font-size: var(--pm-text-m);
  color: #6b7280;
  padding: 6px 10px;
  cursor: pointer;
  border-bottom: 2px solid transparent;
}

.resp-tab.active {
  color: #ff6c37;
  font-weight: 600;
  border-bottom-color: #ff6c37;
}

.resp-body-wrap {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding-top: 8px;
}

.resp-preview {
  flex: 1;
  min-height: 0;
  margin-top: 8px;
  border: 0.5px solid #f2f2f2;
  border-radius: 6px;
  overflow: auto;
  background: #fff;
}

.preview-frame {
  width: 100%;
  height: 100%;
  border: none;
  display: block;
}

.preview-img {
  max-width: 100%;
  max-height: 100%;
  display: block;
  margin: 0 auto;
  padding: 12px;
  object-fit: contain;
}

.resp-scroll {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding-top: 8px;
}

/* 末行完整滚出：内容底部留白 */
.resp-body-cm :deep(.cm-content) {
  padding-bottom: 24px;
}

.resp-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  margin: 0;
  padding: 8px 10px 24px;
  background: #f9f9f9;
  border-radius: 6px;
  font-family: var(--pm-font-code);
  font-size: 11px;
  line-height: 1.6;
  white-space: pre-wrap;
  word-break: break-all;
  color: #303030;
}

.resp-toolbar {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 2px 0 6px;
}

.resp-toolbar-spacer {
  flex: 1;
}

.resp-view-btn {
  border: none;
  background: transparent;
  font-size: 12px;
  color: #6b7280;
  cursor: pointer;
  padding: 2px 8px;
  border-radius: 4px;
}

.resp-view-btn:hover {
  background: #f2f2f2;
}

.resp-view-btn.active {
  color: #ff6c37;
  background: #fff0ea;
  font-weight: 600;
}

.resp-body-cm {
  flex: 1;
  min-height: 0;
  overflow: auto;
  border: 0.5px solid #f2f2f2;
  border-radius: 6px;
}

.resp-body-cm :deep(.cm-editor) {
  font-family: var(--pm-font-code);
  font-size: 11px;
  background: #ffffff;
}

.resp-body-cm :deep(.cm-gutters) {
  background: #fafafa;
  border-right: 0.5px solid #f2f2f2;
}

/* Postman：行号蓝色 */
.resp-body-cm :deep(.cm-lineNumbers .cm-gutterElement) {
  color: #4a90e2;
}

.fmt-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-weight: 600;
}

.fmt-btn .fmt-brace {
  color: #6b7280;
  font-family: var(--pm-font-code);
}

.resp-headers {
  overflow: auto;
  padding: 4px 0;
}

.resp-header-row {
  display: grid;
  grid-template-columns: minmax(140px, 32%) 1fr;
  gap: 10px;
  padding: 3px 0;
  border-bottom: 0.5px solid #f2f2f2;
}

.resp-header-key {
  font-weight: 600;
  color: #303030;
  word-break: break-all;
}

.resp-header-val {
  color: #6b6b6b;
  word-break: break-all;
}

.resp-history {
  overflow: auto;
}

.resp-history-row {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 5px 2px;
  border-bottom: 0.5px solid #f2f2f2;
  font-size: 12px;
}

.resp-history-ts {
  color: #6b7280;
  font-family: var(--pm-font-code);
  font-size: 11px;
}

.resp-history-ms {
  color: #9ca3af;
  margin-left: auto;
}

.resp-history-err {
  color: #e14c3b;
}

/* ---------- Postman 式弹层卡片（Response Time / Size；内容随 NPopover 传送到 body，scope 仍随模板） ---------- */
.pm-pop {
  min-width: 400px;
  padding: 16px 20px;
  background: #ffffff;
  border: 0.5px solid #ededed;
  border-radius: var(--pm-radius-xl);
  box-shadow: var(--pm-shadow-pop);
  font-size: 13px;
  color: var(--pm-content);
  user-select: text;
}

.pm-pop-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: var(--pm-text-xl);
  font-weight: 700;
  padding: 4px 0 8px;
}

.pm-pop-head b {
  font-variant-numeric: tabular-nums;
}

.pm-pop-title {
  display: inline-flex;
  align-items: center;
  gap: 10px;
}

/* Response Time：七阶段瀑布（标签 | 时间轴 | 耗时），未发生阶段灰显 Cache */
.pm-timing-row {
  display: grid;
  grid-template-columns: 150px 1fr 76px;
  gap: 10px;
  align-items: center;
  height: 28px;
}

.pm-timing-label {
  color: var(--pm-content-secondary);
}

.pm-timing-track {
  position: relative;
  height: 16px;
  border-left: 1px solid var(--pm-grey-30);
  border-right: 1px solid var(--pm-grey-30);
}

.pm-timing-bar {
  position: absolute;
  top: 0;
  height: 100%;
  border-radius: 2px;
}

.pm-timing-bar.prepare,
.pm-timing-bar.process {
  background: var(--pm-blue-30);
}

.pm-timing-bar.socket {
  background: var(--pm-yellow-50);
}

.pm-timing-bar.dns {
  background: #b39ddb;
}

.pm-timing-bar.tcp {
  background: var(--pm-blue-50);
}

.pm-timing-bar.waiting {
  background: #ffd6d6;
  border: 1px dashed var(--pm-red-50);
}

.pm-timing-bar.download {
  background: #6db33f;
}

.pm-timing-ms {
  text-align: right;
  color: var(--pm-content-secondary);
  font-variant-numeric: tabular-nums;
}

.pm-timing-row.none .pm-timing-label,
.pm-timing-row.none .pm-timing-ms {
  color: #c0c0c0;
}

/* Response Size / Request Size：总量 + Headers / Body 两行 */
.pm-size-row {
  display: grid;
  grid-template-columns: 1fr auto;
  align-items: center;
  padding: 3px 0 3px 26px;
  color: var(--pm-content-secondary);
}

.pm-size-val {
  font-variant-numeric: tabular-nums;
}

.pm-pop-divider {
  height: 1px;
  background: var(--pm-grey-20);
  margin: 10px 0 6px;
}

/* ---------- Cookies 表（Postman 响应区 Cookies tab） ---------- */
.resp-cookie-row {
  display: grid;
  grid-template-columns: minmax(110px, 1.1fr) minmax(160px, 2.2fr) minmax(110px, 1.2fr) 56px minmax(130px, 1.5fr) 60px 50px 64px;
  gap: 10px;
  align-items: center;
  padding: 5px 2px;
  border-bottom: 0.5px solid #f2f2f2;
  font-size: 12px;
  color: var(--pm-content-secondary);
}

.resp-cookie-head {
  color: var(--pm-content-tertiary);
  font-weight: 600;
  font-size: 11px;
  letter-spacing: 0.3px;
}

.resp-cookie-name {
  font-weight: 600;
  color: var(--pm-content);
  word-break: break-all;
}

.resp-cookie-val {
  font-family: var(--pm-font-code);
  font-size: 11px;
  color: var(--pm-content);
  word-break: break-all;
}

.resp-cookie-row .on {
  color: var(--pm-green-50);
  font-weight: 700;
}

.resp-cookie-row .off {
  color: #c0c0c0;
}
</style>
