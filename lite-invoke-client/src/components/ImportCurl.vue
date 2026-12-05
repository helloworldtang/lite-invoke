<script setup lang="ts">
import { NButton, NInput, NModal } from 'naive-ui'
import { computed, ref } from 'vue'
import { uiMessage } from '../composables/ui'
import { configFromCurl, parseCurl, type ParsedCurl } from '../lib/curl'
import { useTabsStore } from '../stores/tabs'
import { useTreeStore } from '../stores/tree'

const props = defineProps<{ show: boolean }>()
const emit = defineEmits<{ (e: 'update:show', v: boolean): void }>()

const tree = useTreeStore()
const tabs = useTabsStore()
const message = uiMessage()

const text = ref('')

const parsed = computed<ParsedCurl | null>(() => {
  if (!text.value.trim()) return null
  try {
    const p = parseCurl(text.value)
    return p.url ? p : null
  } catch {
    return null
  }
})

const preview = computed(() => {
  const p = parsed.value
  if (!p) return ''
  const extra = [
    p.headers.length > 0 && `头 ${p.headers.length}`,
    p.query.length > 0 && `参数 ${p.query.length}`,
    p.bodyMode !== 'none' && `body ${p.bodyMode}`,
  ]
    .filter(Boolean)
    .join(' · ')
  return `${p.method} ${p.url}${extra ? ' ｜ ' + extra : ''}`
})

const targetLabel = computed(() => tree.inferTargetLabel() ?? '默认集合（根目录）')

function close() {
  emit('update:show', false)
  text.value = ''
}

function deriveName(p: ParsedCurl): string {
  try {
    const u = new URL(p.url.includes('://') ? p.url : `http://${p.url}`)
    const path = u.pathname === '/' ? '' : u.pathname
    return `${p.method} ${u.host}${path}`.slice(0, 60)
  } catch {
    return `${p.method} ${p.url}`.slice(0, 60)
  }
}

async function doImport() {
  const p = parsed.value
  if (!p) return
  try {
    const { id } = await tree.createRequestSmart({
      name: deriveName(p),
      configJson: configFromCurl(p),
    })
    await tabs.open(id)
    message.success('已从 curl 创建请求')
    close()
  } catch (e) {
    message.error(String(e))
  }
}
</script>

<template>
  <n-modal
    :show="props.show"
    preset="dialog"
    title="导入 curl"
    :show-icon="false"
    style="width: 560px"
    @update:show="
      (s: boolean) => {
        if (!s) close()
      }
    "
  >
    <div class="curl-target">将创建到：{{ targetLabel }}（在左侧选中集合 / 文件夹可改变目标）</div>
    <n-input
      v-model:value="text"
      type="textarea"
      :rows="8"
      placeholder="粘贴 curl 命令，例如：&#10;curl -X POST 'https://api.example.com/login' -H 'Content-Type: application/json' -d '{&quot;user&quot;:&quot;u&quot;}'"
      :input-props="{ spellcheck: false }"
    />
    <div v-if="text" class="curl-preview" :class="{ ok: parsed }">
      {{ parsed ? `识别：${preview}` : '无法识别为 curl 命令（需要以 curl 开头且包含 URL）' }}
    </div>
    <template #action>
      <n-button size="small" @click="close">取消</n-button>
      <n-button size="small" type="primary" :disabled="!parsed" @click="doImport">
        导入并创建请求
      </n-button>
    </template>
  </n-modal>
</template>

<style scoped>
.curl-target {
  font-size: 12px;
  color: #9ca3af;
  margin-bottom: 8px;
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
