<script setup lang="ts">
import { json } from '@codemirror/lang-json'
import { indentationMarkers } from '@replit/codemirror-indentation-markers'
import { basicSetup } from 'codemirror'
import { computed } from 'vue'
import { Codemirror } from 'vue-codemirror'

const props = defineProps<{ modelValue: string; lang: 'json' | 'text'; height?: string }>()
const emit = defineEmits<{ (e: 'update:modelValue', v: string): void }>()

const extensions = computed(() => {
  const exts = [basicSetup]
  // JSON 模式带缩进参考线：一眼看出已格式化（Postman 同款），嵌套层级对齐可见
  if (props.lang === 'json') exts.push(json(), indentationMarkers())
  return exts
})
</script>

<template>
  <Codemirror
    :model-value="modelValue"
    :extensions="extensions"
    :style="{ height: height ?? '220px', border: '0.5px solid #e5e7eb', borderRadius: '6px' }"
    :indent-with-tab="true"
    :tab-size="2"
    @update:model-value="(v: string) => emit('update:modelValue', v)"
  />
</template>
