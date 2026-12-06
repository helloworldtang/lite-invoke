<script setup lang="ts">
import { NButton, NInput, NModal } from 'naive-ui'
import { ref, watch } from 'vue'
import { useEnvStore, type EnvItem } from '../stores/env'
import type { KvRow } from '../types'
import KvTable from './KvTable.vue'

const props = defineProps<{ show: boolean; editId: string | null }>()
const emit = defineEmits<{ 'update:show': [boolean] }>()
const env = useEnvStore()

const name = ref('')
const rows = ref<KvRow[]>([])
const editing = ref<EnvItem | null>(null)

watch(
  () => props.show,
  s => {
    if (!s) return
    editing.value = props.editId ? (env.items.find(e => e.id === props.editId) ?? null) : null
    name.value = editing.value?.name ?? ''
    rows.value = (editing.value?.vars ?? []).map(r => ({ ...r }))
  },
)

async function save() {
  const n = name.value.trim()
  if (!n) return
  const vars = rows.value.filter(r => r.key.trim() || r.value.trim())
  const id = editing.value?.id ?? `env-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`
  await env.upsert({ id, name: n, vars })
  emit('update:show', false)
}

// 模板插值里不能写字面 {{key}}（}} 会提前终止插值），放 script 常量
const VAR_HINT = '用 {{key}} 在 URL、参数、Header、Body 里引用变量。'
</script>

<template>
  <n-modal
    :show="show"
    preset="card"
    :title="editing ? `编辑环境 · ${editing.name}` : '新建环境'"
    style="width: 560px"
    @update:show="emit('update:show', $event)"
  >
    <div class="env-form">
      <span class="env-label">名称</span>
      <n-input v-model:value="name" size="small" placeholder="如：生产环境 / 测试环境" />
    </div>
    <p class="env-hint">{{ VAR_HINT }}</p>
    <KvTable :rows="rows" empty-hint="定义变量，如 baseUrl = https://api.example.com" />
    <template #footer>
      <div class="env-foot">
        <n-button size="small" @click="emit('update:show', false)">取消</n-button>
        <n-button size="small" type="primary" :disabled="!name.trim()" @click="save">保存</n-button>
      </div>
    </template>
  </n-modal>
</template>

<style scoped>
.env-form {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 10px;
}

.env-label {
  font-size: 12px;
  color: #6b7280;
  flex: none;
}

.env-hint {
  font-size: 11px;
  color: #9ca3af;
  margin: 0 0 10px;
}

.env-foot {
  display: flex;
  justify-content: flex-end;
  gap: 10px;
}
</style>
