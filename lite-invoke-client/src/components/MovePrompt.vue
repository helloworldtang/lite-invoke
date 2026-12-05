<script setup lang="ts">
import { NButton, NModal, NTreeSelect, type TreeOption } from 'naive-ui'
import { computed, ref, watch } from 'vue'
import { finishMovePrompt, movePromptState } from '../composables/prompts'
import { useTreeStore } from '../stores/tree'

const tree = useTreeStore()
const target = ref<string | null>(null)

watch(
  () => movePromptState.show,
  show => {
    if (show) target.value = null
  },
)

const options = computed<TreeOption[]>(() => {
  const col = tree.collections.find(c => c.id === movePromptState.collectionId)
  if (!col) return []
  const mapFolders = (nodes: typeof col.children): TreeOption[] =>
    nodes
      .filter(n => n.kind === 'folder')
      .map(n => ({ key: n.id, label: n.name, children: mapFolders(n.children) }))
  return [{ key: '__root__', label: '（集合根目录）' }, ...mapFolders(col.children)]
})

function ok() {
  finishMovePrompt(target.value === '__root__' ? '' : (target.value ?? null))
}
</script>

<template>
  <n-modal
    :show="movePromptState.show"
    preset="dialog"
    title="移动到…"
    :show-icon="false"
    @update:show="
      (s: boolean) => {
        if (!s) finishMovePrompt(null)
      }
    "
  >
    <n-tree-select
      v-model:value="target"
      :options="options"
      default-expand-all
      clearable
      placeholder="选择目标文件夹"
    />
    <template #action>
      <n-button size="small" @click="finishMovePrompt(null)">取消</n-button>
      <n-button size="small" type="primary" :disabled="!target" @click="ok">移动</n-button>
    </template>
  </n-modal>
</template>
