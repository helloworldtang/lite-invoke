<script setup lang="ts">
import { SearchOutline } from '@vicons/ionicons5'
import { json } from '@codemirror/lang-json'
import { basicSetup, EditorView } from 'codemirror'
import { openSearchPanel } from '@codemirror/search'
import { syntaxHighlighting } from '@codemirror/language'
import { NDropdown, NIcon } from 'naive-ui'
import { computed, ref } from 'vue'
import { Codemirror } from 'vue-codemirror'
import { pmHighlight } from '../lib/cmTheme'

/**
 * SSE 事件详情查看器（Postman 式：点行，在行正下方展开）：JSON 自动美化 / Raw 切换、⌘F 查找、复制。
 * 内容随行高自增，超过上限后内部滚动。
 */
const props = defineProps<{ data: string }>()

type DetailFormat = 'json' | 'raw'
const DETAIL_OPTIONS = [
  { label: 'JSON', key: 'json' },
  { label: 'Raw', key: 'raw' },
]
const detailFormat = ref<DetailFormat>('json')

const prettyJson = computed<string | null>(() => {
  const t = props.data.trim()
  if (!t || t.length > 1_000_000) return null
  try {
    return JSON.stringify(JSON.parse(t), null, 2)
  } catch {
    return null
  }
})

const text = computed(() =>
  detailFormat.value === 'json' && prettyJson.value !== null ? prettyJson.value : props.data,
)

/* 随内容自增高到上限后内部滚动（CodeMirror 文档的 maxHeight 配方） */
const autoHeight = EditorView.theme({ '&': { maxHeight: '320px' }, '.cm-scroller': { overflow: 'auto' } })

const extensions = computed(() => {
  const exts = [basicSetup, EditorView.lineWrapping, EditorView.editable.of(false), syntaxHighlighting(pmHighlight), autoHeight]
  if (detailFormat.value === 'json' && prettyJson.value !== null) exts.push(json())
  return exts
})

/* view 存 unknown：vue-codemirror 的 ready payload 是打包的结构化类型，与 @codemirror/search 的类不名义兼容 */
let view: unknown = null

function onReady(payload: { view: unknown }) {
  view = payload.view
}

function openSearch() {
  if (view) openSearchPanel(view as Parameters<typeof openSearchPanel>[0])
}

function copy() {
  void window.navigator.clipboard.writeText(text.value)
}
</script>

<template>
  <div class="sse-ev-detail" @click.stop>
    <div class="sse-ev-bar">
      <n-dropdown
        :options="DETAIL_OPTIONS"
        size="small"
        trigger="click"
        @select="(k: string) => (detailFormat = k as DetailFormat)"
      >
        <button class="sse-ev-btn fmt">{{ detailFormat.toUpperCase() }} ▾</button>
      </n-dropdown>
      <span class="sse-ev-spacer" />
      <button class="sse-ev-btn" title="在事件内容里查找（⌘F）" @click="openSearch">
        <n-icon :size="13"><SearchOutline /></n-icon>
      </button>
      <button class="sse-ev-btn" @click="copy">复制</button>
    </div>
    <Codemirror :model-value="text" :extensions="extensions" @ready="onReady" />
  </div>
</template>

<style scoped>
.sse-ev-detail {
  padding: 2px 8px 6px 32px;
  border-bottom: 0.5px solid #ededed;
  background: #ffffff;
}

.sse-ev-bar {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 2px 0;
}

.sse-ev-btn {
  border: none;
  background: transparent;
  font-size: 12px;
  color: #6b7280;
  cursor: pointer;
  padding: 2px 8px;
  border-radius: 4px;
}

.sse-ev-btn:hover {
  background: #f2f2f2;
}

.sse-ev-btn.fmt {
  font-weight: 600;
}

.sse-ev-spacer {
  flex: 1;
}

.sse-ev-detail :deep(.cm-editor) {
  font-family: var(--pm-font-code);
  font-size: 11px;
  background: #ffffff;
}

.sse-ev-detail :deep(.cm-gutters) {
  background: #fafafa;
  border-right: 0.5px solid #f2f2f2;
}

/* Postman：行号蓝色 */
.sse-ev-detail :deep(.cm-lineNumbers .cm-gutterElement) {
  color: #4a90e2;
}

.sse-ev-detail :deep(.cm-panels) {
  font-size: 11px;
}
</style>
