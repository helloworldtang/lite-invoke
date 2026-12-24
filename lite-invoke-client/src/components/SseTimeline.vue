<script setup lang="ts">
import { ArrowDown, ChevronDown, InformationCircle, SearchOutline } from '@vicons/ionicons5'
import { json } from '@codemirror/lang-json'
import { basicSetup, EditorView } from 'codemirror'
import { openSearchPanel } from '@codemirror/search'
import { syntaxHighlighting } from '@codemirror/language'
import { NDropdown, NIcon } from 'naive-ui'
import { computed, ref } from 'vue'
import { Codemirror } from 'vue-codemirror'
import { pmHighlight } from '../lib/cmTheme'
import type { SseEvent } from '../types'

/**
 * Postman 式 SSE 事件时间线：内容筛选 + 最新在上的事件行（方向箭头 / 事件名徽标 / 预览 / 时间戳 / 展开）
 * + 点行在下方展开详情查看器（JSON 自动美化）。
 * 同时服务两类上游：专用 SSE 请求（事件带 ts，实时追加）与 HTTP 响应里的 event-stream 原文解析结果（无 ts）。
 */
const props = defineProps<{ events: SseEvent[] }>()

/* ---------- 内容筛选（事件名 + 数据，大小写不敏感） ---------- */
const filter = ref('')

/** 最新在上（Postman 时间线序）；返回原数组下标，push-only 追加不挪动已有行 */
const rows = computed<number[]>(() => {
  const f = filter.value.trim().toLowerCase()
  const idxs: number[] = []
  for (let i = props.events.length - 1; i >= 0; i--) {
    if (!f) {
      idxs.push(i)
      continue
    }
    const ev = props.events[i]
    if ((ev.data ?? '').toLowerCase().includes(f) || (ev.event ?? '').toLowerCase().includes(f)) idxs.push(i)
  }
  return idxs
})

/* ---------- 选中行 → 下方详情查看器 ---------- */
const selected = ref<number | null>(null)

function toggle(i: number) {
  selected.value = selected.value === i ? null : i
}

const selectedEv = computed<SseEvent | null>(() =>
  selected.value == null ? null : (props.events[selected.value] ?? null),
)

type DetailFormat = 'json' | 'raw'
const DETAIL_OPTIONS = [
  { label: 'JSON', key: 'json' },
  { label: 'Raw', key: 'raw' },
]
const detailFormat = ref<DetailFormat>('json')

const detailData = computed(() => selectedEv.value?.data ?? '')
const detailJson = computed<string | null>(() => {
  const t = detailData.value.trim()
  if (!t || t.length > 1_000_000) return null
  try {
    return JSON.stringify(JSON.parse(t), null, 2)
  } catch {
    return null
  }
})

const prettyDetail = computed(() =>
  detailFormat.value === 'json' && detailJson.value !== null ? detailJson.value : detailData.value,
)

const detailExts = computed(() => {
  const exts = [basicSetup, EditorView.lineWrapping, EditorView.editable.of(false), syntaxHighlighting(pmHighlight)]
  if (detailFormat.value === 'json' && detailJson.value !== null) exts.push(json())
  return exts
})

function copyDetail() {
  void window.navigator.clipboard.writeText(prettyDetail.value)
}

/* ---------- 详情查看器内查找（Postman：放大镜 / ⌘F） ---------- */
/* view 存 unknown：vue-codemirror 的 ready payload 是打包的结构化类型，与 @codemirror/search 的类不名义兼容 */
let detailView: unknown = null

function onDetailReady(payload: { view: unknown }) {
  detailView = payload.view
}

function openDetailSearch() {
  if (detailView) openSearchPanel(detailView as Parameters<typeof openSearchPanel>[0])
}

/* ---------- 行内展示 ---------- */
/** 预览压成单行并截断，行数多时保持 DOM 轻量 */
function previewOf(ev: SseEvent): string {
  const t = (ev.data ?? '').replace(/\n/g, ' ')
  return t.length > 400 ? `${t.slice(0, 400)}…` : t
}

function fmtTs(ts?: number): string {
  if (!ts) return ''
  const d = new Date(ts)
  return `${d.toLocaleTimeString('zh-CN', { hour12: false })}.${String(d.getMilliseconds()).padStart(3, '0')}`
}

function badgeOf(ev: SseEvent): string | null {
  if (ev.type === 'error') return 'ERROR'
  if (ev.type !== 'event') return null // open / done 系统行不挂徽标
  const name = ev.event ?? ''
  return !name || name === 'message' ? null : name
}

function kindClass(ev: SseEvent): string {
  if (ev.type === 'error') return 'is-error'
  if (ev.type === 'open' || ev.type === 'done') return 'is-sys'
  return ''
}

/* 事件名徽标配色：按名字哈希从固定色板取色（Postman 式多色徽标） */
const BADGE_COLORS: Array<{ color: string; background: string }> = [
  { color: '#92400e', background: '#fef3c7' },
  { color: '#b91c1c', background: '#fee2e2' },
  { color: '#6d28d9', background: '#ede9fe' },
  { color: '#0369a1', background: '#e0f2fe' },
  { color: '#047857', background: '#d1fae5' },
  { color: '#be185d', background: '#fce7f3' },
]

function badgeStyleOf(ev: SseEvent): { color: string; background: string } {
  if (ev.type === 'error') return BADGE_COLORS[1]
  let h = 0
  const name = badgeOf(ev) ?? ''
  for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) >>> 0
  return BADGE_COLORS[h % BADGE_COLORS.length]
}

/* ---------- 行 ⓘ 元信息（Postman：带 id 的事件悬停可看详情） ---------- */
function fmtBytes(n: number): string {
  if (n < 1024) return `${n} B`
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`
  return `${(n / 1024 / 1024).toFixed(2)} MB`
}

function metaTitleOf(ev: SseEvent): string {
  const size = new TextEncoder().encode(ev.data ?? '').length
  return [
    `事件 ${ev.event || 'message'}`,
    ev.id ? `id ${ev.id}` : '',
    `大小 ${fmtBytes(size)}`,
    ev.ts ? `接收于 ${fmtTs(ev.ts)}` : '',
  ]
    .filter(Boolean)
    .join('\n')
}
</script>

<template>
  <div class="sse-tl">
    <!-- 筛选条 -->
    <div class="sse-tl-filter">
      <n-icon :size="13" class="sse-tl-search"><SearchOutline /></n-icon>
      <input v-model="filter" class="sse-tl-input" type="text" placeholder="按内容筛选事件" spellcheck="false" />
      <button v-if="filter" class="sse-tl-clear" title="清空筛选" @click="filter = ''">×</button>
    </div>

    <!-- 事件时间线（最新在上） -->
    <div class="sse-tl-list">
      <div
        v-for="i in rows"
        :key="i"
        class="sse-tl-row"
        :class="[kindClass(props.events[i]), { sel: selected === i }]"
        @click="toggle(i)"
      >
        <n-icon :size="13" class="sse-tl-dir"><ArrowDown /></n-icon>
        <span
          v-if="badgeOf(props.events[i])"
          class="sse-tl-badge"
          :style="badgeStyleOf(props.events[i])"
        >
          {{ badgeOf(props.events[i]) }}
        </span>
        <span class="sse-tl-preview">{{ previewOf(props.events[i]) }}</span>
        <n-icon
          v-if="props.events[i].id"
          class="sse-tl-info"
          :size="12"
          :title="metaTitleOf(props.events[i])"
        >
          <InformationCircle />
        </n-icon>
        <span class="sse-tl-ts">{{ fmtTs(props.events[i].ts) }}</span>
        <n-icon :size="12" class="sse-tl-chev" :class="{ open: selected === i }"><ChevronDown /></n-icon>
      </div>
      <div v-if="rows.length === 0" class="sse-tl-empty">
        {{ props.events.length ? '无匹配事件' : '暂无事件' }}
      </div>
    </div>

    <!-- 详情查看器（点行展开，占下方固定高度） -->
    <template v-if="selectedEv">
      <div class="sse-tl-detail-bar">
        <n-dropdown
          :options="DETAIL_OPTIONS"
          size="small"
          trigger="click"
          @select="(k: string) => (detailFormat = k as DetailFormat)"
        >
          <button class="sse-tl-btn fmt">{{ detailFormat.toUpperCase() }} ▾</button>
        </n-dropdown>
        <span class="sse-tl-spacer" />
        <button class="sse-tl-btn" title="在事件内容里查找（⌘F）" @click="openDetailSearch">
          <n-icon :size="13"><SearchOutline /></n-icon>
        </button>
        <button class="sse-tl-btn" @click="copyDetail">复制</button>
      </div>
      <div class="sse-tl-detail">
        <Codemirror
          :model-value="prettyDetail"
          :extensions="detailExts"
          :style="{ height: '100%' }"
          @ready="onDetailReady"
        />
      </div>
    </template>
  </div>
</template>

<style scoped>
.sse-tl {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding-top: 8px;
}

.sse-tl-filter {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
  max-width: 420px;
  padding: 4px 10px;
  background: #f4f4f5;
  border: 0.5px solid #e5e7eb;
  border-radius: 6px;
}

.sse-tl-search {
  color: #9ca3af;
  flex: none;
}

.sse-tl-input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  font-size: 12px;
  color: #303030;
}

.sse-tl-input::placeholder {
  color: #9ca3af;
}

.sse-tl-clear {
  flex: none;
  border: none;
  background: transparent;
  color: #6b7280;
  font-size: 14px;
  cursor: pointer;
  padding: 0 2px;
  line-height: 1;
}

.sse-tl-list {
  flex: 1;
  min-height: 0;
  overflow: auto;
  margin-top: 6px;
  background: #f9f9f9;
  border-radius: 6px;
  padding: 2px 10px;
}

.sse-tl-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 2px;
  border-bottom: 0.5px solid #ededed;
  cursor: pointer;
  user-select: none;
}

.sse-tl-row:hover {
  background: #f1f1f2;
}

.sse-tl-row.sel {
  background: #f1f1f2;
}

.sse-tl-dir {
  flex: none;
  color: #3a82e6;
}

.sse-tl-badge {
  flex: none;
  font-size: 10px;
  font-weight: 600;
  padding: 1px 8px;
  border-radius: 9999px;
  max-width: 180px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sse-tl-preview {
  flex: 1;
  min-width: 0;
  font-family: var(--pm-font-code);
  font-size: 11px;
  color: #303030;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.sse-tl-ts {
  flex: none;
  font-family: var(--pm-font-code);
  font-size: 10px;
  color: #a6a6a6;
}

/* ⓘ 悬停浮现（Postman：带 id 的事件行悬停出元信息入口） */
.sse-tl-info {
  flex: none;
  color: #9ca3af;
  opacity: 0;
  transition: opacity 0.12s;
}

.sse-tl-row:hover .sse-tl-info {
  opacity: 1;
}

.sse-tl-chev {
  flex: none;
  color: #9ca3af;
  transition: transform 0.15s;
}

.sse-tl-chev.open {
  transform: rotate(180deg);
}

.sse-tl-row.is-sys .sse-tl-preview,
.sse-tl-row.is-sys .sse-tl-ts {
  color: #9ca3af;
  font-style: italic;
}

.sse-tl-row.is-error .sse-tl-preview {
  color: #e14c3b;
}

.sse-tl-empty {
  color: #9ca3af;
  font-size: 12px;
  padding: 20px 0;
  text-align: center;
}

.sse-tl-detail-bar {
  flex: none;
  display: flex;
  align-items: center;
  gap: 4px;
  border-top: 0.5px solid #e5e7eb;
  margin-top: 6px;
  padding: 4px 0;
}

.sse-tl-btn {
  border: none;
  background: transparent;
  font-size: 12px;
  color: #6b7280;
  cursor: pointer;
  padding: 2px 8px;
  border-radius: 4px;
}

.sse-tl-btn:hover {
  background: #f2f2f2;
}

.sse-tl-btn.fmt {
  font-weight: 600;
}

.sse-tl-spacer {
  flex: 1;
}

.sse-tl-detail {
  flex: none;
  height: 38%;
  min-height: 140px;
  overflow: hidden;
  border: 0.5px solid #f2f2f2;
  border-radius: 6px;
}

.sse-tl-detail :deep(.cm-editor) {
  font-family: var(--pm-font-code);
  font-size: 11px;
  background: #ffffff;
}

.sse-tl-detail :deep(.cm-gutters) {
  background: #fafafa;
  border-right: 0.5px solid #f2f2f2;
}

/* Postman：行号蓝色 */
.sse-tl-detail :deep(.cm-lineNumbers .cm-gutterElement) {
  color: #4a90e2;
}
</style>
