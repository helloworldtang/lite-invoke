<script setup lang="ts">
import { TrashOutline } from '@vicons/ionicons5'
import { NButton, NCheckbox, NIcon, NInput } from 'naive-ui'
import { ref, watch } from 'vue'
import type { KvRow } from '../types'

const props = defineProps<{ rows: KvRow[]; emptyHint?: string }>()

/** 始终保留一行空行供输入（Postman 式），输入任意内容后自动追加新空行 */
function ensureTail() {
  const last = props.rows[props.rows.length - 1]
  if (!last || last.key || last.value || last.description) {
    props.rows.push({ key: '', value: '', enabled: true, description: '' })
  }
}

watch(
  () => props.rows,
  () => ensureTail(),
  { immediate: true },
)

function removeRow(i: number) {
  props.rows.splice(i, 1)
  ensureTail()
}

/* ---------- Bulk Edit（Postman 式批量编辑）：key:value 每行一条，# 开头 = 禁用 ---------- */
const bulkMode = ref(false)
const bulkText = ref('')

function toBulk() {
  bulkText.value = props.rows
    .filter(r => r.key || r.value)
    .map(r => (r.enabled ? '' : '# ') + `${r.key}:${r.value}`)
    .join('\n')
  bulkMode.value = true
}

function applyBulk() {
  const rows: KvRow[] = []
  for (const line of bulkText.value.split('\n')) {
    const t = line.trim()
    if (!t) continue
    let disabled = false
    let body = t
    if (body.startsWith('#')) {
      disabled = true
      body = body.slice(1).trim()
    }
    const idx = body.indexOf(':')
    if (idx <= 0) continue
    rows.push({
      key: body.slice(0, idx).trim(),
      value: body.slice(idx + 1).trim(),
      enabled: !disabled,
      description: '',
    })
  }
  props.rows.splice(0, props.rows.length, ...rows)
  ensureTail()
  bulkMode.value = false
}
</script>

<template>
  <div class="kv-table">
    <div class="kv-toolbar">
      <template v-if="bulkMode">
        <span class="kv-bulk-hint">每行一条 key:value，# 开头 = 禁用</span>
        <button class="kv-bulk-btn" @click="applyBulk">✓ Key-Value 视图</button>
      </template>
      <template v-else>
        <span />
        <button class="kv-bulk-btn" title="批量编辑（key:value 每行一条）" @click="toBulk">Bulk Edit</button>
      </template>
    </div>
    <n-input
      v-if="bulkMode"
      v-model:value="bulkText"
      type="textarea"
      :autosize="{ minRows: 6, maxRows: 16 }"
      placeholder="Accept-Language: zh-CN&#10;X-Request-Id: {{uuid}}&#10;# X-Debug: 1"
      :input-props="{ spellcheck: false }"
      class="kv-bulk-area"
    />
    <template v-else>
      <div class="kv-head">
        <span class="kv-check" />
        <span>Key</span>
        <span>Value</span>
        <span>Description</span>
        <span class="kv-op" />
      </div>
      <div v-for="(row, i) in rows" :key="i" class="kv-row">
        <n-checkbox v-model:checked="row.enabled" size="small" class="kv-check" />
        <n-input
          v-model:value="row.key"
          size="small"
          placeholder="Key"
          :input-props="{ spellcheck: false }"
          @input="ensureTail"
        />
        <n-input
          v-model:value="row.value"
          size="small"
          placeholder="Value"
          :input-props="{ spellcheck: false }"
          @input="ensureTail"
        />
        <n-input
          v-model:value="row.description"
          size="small"
          placeholder="Description"
          @input="ensureTail"
        />
        <n-button quaternary circle size="tiny" class="kv-del" @click="removeRow(i)">
          <n-icon :size="13"><TrashOutline /></n-icon>
        </n-button>
      </div>
      <div v-if="emptyHint && rows.length <= 1 && !rows[0]?.key" class="kv-hint">{{ emptyHint }}</div>
    </template>
  </div>
</template>

<style scoped>
.kv-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 0 4px;
}

.kv-bulk-btn {
  border: none;
  background: transparent;
  font-size: 11px;
  color: #3a82e6;
  cursor: pointer;
  padding: 2px 6px;
  border-radius: 4px;
}

.kv-bulk-btn:hover {
  background: #eef4fe;
}

.kv-bulk-hint {
  font-size: 11px;
  color: #9ca3af;
}

.kv-bulk-area {
  margin-bottom: 6px;
}

.kv-head,
.kv-row {
  display: grid;
  grid-template-columns: 24px 1fr 1.2fr 1fr 24px;
  gap: 8px;
  align-items: center;
}

.kv-head {
  font-size: 12px;
  color: #9ca3af;
  padding: 2px 0 6px;
}

.kv-row {
  padding: 2px 0;
}

.kv-check {
  justify-self: center;
}

.kv-del {
  opacity: 0;
  transition: opacity 0.12s;
}

.kv-row:hover .kv-del {
  opacity: 1;
}

.kv-hint {
  font-size: 12px;
  color: #9ca3af;
  padding: 6px 0 0 32px;
}
</style>
