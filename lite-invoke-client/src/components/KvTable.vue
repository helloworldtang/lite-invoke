<script setup lang="ts">
import { TrashOutline } from '@vicons/ionicons5'
import { NButton, NCheckbox, NIcon, NInput } from 'naive-ui'
import { watch } from 'vue'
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
</script>

<template>
  <div class="kv-table">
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
  </div>
</template>

<style scoped>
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
