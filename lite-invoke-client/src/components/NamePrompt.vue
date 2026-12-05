<script setup lang="ts">
import { NButton, NInput, NModal } from 'naive-ui'
import { ref, watch } from 'vue'
import { finishNamePrompt, namePromptState } from '../composables/prompts'

const value = ref('')

watch(
  () => namePromptState.show,
  show => {
    if (show) value.value = namePromptState.initial
  },
)

function ok() {
  const v = value.value.trim()
  if (!v) return
  finishNamePrompt(v)
}
</script>

<template>
  <n-modal
    :show="namePromptState.show"
    preset="dialog"
    :title="namePromptState.title"
    :show-icon="false"
    @update:show="
      (s: boolean) => {
        if (!s) finishNamePrompt(null)
      }
    "
  >
    <n-input v-model:value="value" placeholder="输入名称" autofocus @keydown.enter="ok" />
    <template #action>
      <n-button size="small" @click="finishNamePrompt(null)">取消</n-button>
      <n-button size="small" type="primary" :disabled="!value.trim()" @click="ok">
        {{ namePromptState.okText }}
      </n-button>
    </template>
  </n-modal>
</template>
