<script setup lang="ts">
import { NButton, NModal } from 'naive-ui'
import { ref, watch } from 'vue'
import { useTreeStore } from '../stores/tree'
import type { KvRow } from '../types'
import KvTable from './KvTable.vue'

const props = defineProps<{ show: boolean; collectionId: string; collectionName: string }>()
const emit = defineEmits<{ 'update:show': [boolean] }>()
const tree = useTreeStore()
const rows = ref<KvRow[]>([])

watch(
  () => props.show,
  s => {
    if (s) rows.value = tree.headersOf(props.collectionId).map(r => ({ ...r }))
  },
)

async function save() {
  const real = rows.value.filter(r => r.key.trim() || r.value.trim())
  await tree.saveCollectionHeaders(props.collectionId, real)
  emit('update:show', false)
}
</script>

<template>
  <n-modal
    :show="show"
    preset="card"
    :title="`集合级请求头 · ${collectionName}`"
    style="width: 600px"
    @update:show="emit('update:show', $event)"
  >
    <p class="ch-hint">对该集合内所有 HTTP / SSE 请求生效；同名 Key 以请求级为准。</p>
    <KvTable :rows="rows" />
    <template #footer>
      <div class="ch-foot">
        <n-button size="small" @click="emit('update:show', false)">取消</n-button>
        <n-button size="small" type="primary" @click="save">保存</n-button>
      </div>
    </template>
  </n-modal>
</template>

<style scoped>
.ch-hint {
  font-size: 12px;
  color: #9ca3af;
  margin: 0 0 10px;
}

.ch-foot {
  display: flex;
  justify-content: flex-end;
  gap: 10px;
}
</style>
