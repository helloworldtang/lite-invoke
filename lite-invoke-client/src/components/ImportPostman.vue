<script setup lang="ts">
import { NButton, NInput, NModal } from 'naive-ui'
import { computed, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { uiMessage } from '../composables/ui'
import { useTreeStore } from '../stores/tree'
import type { ImportResult } from '../types'

const props = defineProps<{ show: boolean }>()
const emit = defineEmits<{ (e: 'update:show', v: boolean): void }>()

const tree = useTreeStore()
const message = uiMessage()

const text = ref('')
const busy = ref(false)

const parsed = computed(() => {
  if (!text.value.trim()) return null
  try {
    const v = JSON.parse(text.value)
    if (v && typeof v === 'object' && Array.isArray(v.item)) return v
    return null
  } catch {
    return null
  }
})

const previewName = computed(() =>
  parsed.value?.info?.name ? String(parsed.value.info.name) : '',
)

function close() {
  emit('update:show', false)
  text.value = ''
}

async function doImport() {
  if (!parsed.value || busy.value) return
  busy.value = true
  try {
    const r = await invoke<ImportResult>('import_postman', { json: text.value })
    await tree.load()
    message.success(`已导入集合：${r.requests} 个请求、${r.folders} 个文件夹${r.skipped ? `，跳过 ${r.skipped} 项` : ''}`)
    close()
  } catch (e) {
    message.error(String(e))
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <n-modal
    :show="props.show"
    preset="dialog"
    title="导入 Postman 集合"
    :show-icon="false"
    style="width: 560px"
    @update:show="
      (s: boolean) => {
        if (!s) close()
      }
    "
  >
    <div class="curl-target">
      从 Postman 导出 Collection v2.1 JSON（Postman → Collection → Export → Collection v2.1），粘贴到下面。
      认证配置与脚本暂不导（阶段 C 后处理）。
    </div>
    <n-input
      v-model:value="text"
      type="textarea"
      :rows="10"
      placeholder='粘贴 Collection JSON，例如 { "info": { "name": "…", "schema": … }, "item": […] }'
      :input-props="{ spellcheck: false }"
    />
    <div v-if="text" class="curl-preview" :class="{ ok: parsed }">
      {{ parsed ? `识别成功：${previewName || '（未命名集合）'}` : '无法识别：需要包含 info 与 item 数组的 Collection v2.1 JSON' }}
    </div>
    <template #action>
      <n-button size="small" @click="close">取消</n-button>
      <n-button size="small" type="primary" :disabled="!parsed || busy" @click="doImport">
        {{ busy ? '导入中…' : '导入并创建集合' }}
      </n-button>
    </template>
  </n-modal>
</template>

<style scoped>
.curl-target {
  font-size: 12px;
  color: #9ca3af;
  margin-bottom: 8px;
  line-height: 1.6;
}

.curl-preview {
  font-size: 12px;
  color: #dc2626;
  margin-top: 8px;
  word-break: break-all;
}

.curl-preview.ok {
  color: #16a34a;
}
</style>
