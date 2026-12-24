<script setup lang="ts">
import {
  NButton,
  NDropdown,
  NIcon,
  NInput,
  NInputNumber,
  NRadioButton,
  NRadioGroup,
  NSelect,
  NSplit,
  NSwitch,
  NTabPane,
  NTabs,
  NTag,
  NTooltip,
  type DropdownOption,
  type SelectOption,
} from 'naive-ui'
import { Add, ChevronDownOutline, PulseOutline, SaveOutline, TerminalOutline } from '@vicons/ionicons5'
import { computed, h, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { promptName } from '../composables/prompts'
import { uiMessage } from '../composables/ui'
import { configFromCurl, looksLikeCurl, parseCurl } from '../lib/curl'
import { beautifyJson, inferSchemaLines } from '../lib/schema'
import { useTabsStore } from '../stores/tabs'
import { useTreeStore } from '../stores/tree'
import {
  bodyOf,
  defaultCredConfig,
  kvOf,
  patchSettings,
  settingsOf,
  type BodyMode,
  type InjectionDto,
  type KvRow,
  type RequestType,
  type StoredCredential,
} from '../types'
import CodeEditor from './CodeEditor.vue'
import ImportCurl from './ImportCurl.vue'
import ImportPostman from './ImportPostman.vue'
import KvTable from './KvTable.vue'
import ResponsePanel from './ResponsePanel.vue'

const METHOD_COLORS: Record<string, string> = {
  GET: '#16a34a',
  POST: '#d97706',
  PUT: '#2563eb',
  PATCH: '#7c3aed',
  DELETE: '#dc2626',
  HEAD: '#0d9488',
  OPTIONS: '#db2777',
}

const HTTP_METHODS = ['GET', 'POST', 'PUT', 'DELETE', 'PATCH', 'HEAD', 'OPTIONS']

const TYPES: { key: RequestType; label: string }[] = [
  { key: 'http', label: 'HTTP' },
  { key: 'sse', label: 'SSE' },
  { key: 'grpc', label: 'gRPC' },
]

const BODY_MODES: BodyMode[] = ['none', 'raw', 'urlencoded', 'formdata', 'binary']

const tabs = useTabsStore()
const tree = useTreeStore()

/* ---------- 无标签欢迎页（空请求新建 + curl/Postman 导入直达） ---------- */
const showCurlImport = ref(false)
const showPostmanImport = ref(false)

/** 「新建请求」按钮 / 双击空白：smart = 选中集合优先；default = 固定落默认集合（双击走这个） */
async function quickNew(target: 'smart' | 'default' = 'smart') {
  try {
    const { id } = await tree.createRequestSmart({ type: 'http', preferDefault: target === 'default' })
    await tabs.open(id)
  } catch (e) {
    uiMessage().error(String(e))
  }
}

/** 双击欢迎页空白 = 新建请求（与 tab 栏双击同款，落默认集合）；双击按钮不触发 */
function onEmptyDblclick(e: MouseEvent) {
  if ((e.target as HTMLElement | null)?.closest('.n-button')) return
  void quickNew('default')
}
const message = uiMessage()

const t = computed(() => tabs.active)
const dirty = computed(() => (t.value ? tabs.isDirty(t.value) : false))
const activePane = ref('params')

const typeInfo = computed(() => TYPES.find(x => x.key === t.value?.draftType) ?? TYPES[0])
const isGrpc = computed(() => t.value?.draftType === 'grpc')
const isSse = computed(() => t.value?.draftType === 'sse')
const typeOptions = computed<DropdownOption[]>(() =>
  TYPES.map(x => ({
    key: x.key,
    label: x.key === 'http' ? 'HTTP' : x.key === 'sse' ? 'SSE' : 'gRPC',
  })),
)

function onTypeSelect(key: string) {
  const tab = t.value
  if (!tab || key === tab.draftType) return
  tabs.switchType(key as RequestType)
  message.success('已切换类型，字段已重置为默认')
}

const breadcrumb = computed(() => {
  if (!t.value) return ''
  const colName = tree.collections.find(c => c.id === t.value!.saved.collectionId)?.name ?? ''
  const folderName = t.value.saved.folderId
    ? (tree.index.get(t.value.saved.folderId)?.node.name ?? '')
    : ''
  return [colName, folderName].filter(Boolean).join(' / ')
})

/* ---------- Method / URL（http·sse） ---------- */

const methodValue = computed({
  get: () => String(t.value?.draftConfig.method ?? 'GET'),
  set: (v: string) => {
    if (t.value) Object.assign(t.value.draftConfig, { method: v })
  },
})

const urlValue = computed({
  get: () => String(t.value?.draftConfig.url ?? ''),
  set: (v: string) => {
    if (t.value) Object.assign(t.value.draftConfig, { url: v })
  },
})

const methodOptions = computed<SelectOption[]>(() => HTTP_METHODS.map(m => ({ label: m, value: m })))

function renderMethodLabel(option: SelectOption) {
  const color = METHOD_COLORS[String(option.value)] ?? '#374151'
  return h('span', { class: 'method-label', style: { color } }, String(option.value))
}

/* ---------- Params / Headers / Body ---------- */

const queryRows = computed<KvRow[]>(() => (t.value ? kvOf(t.value.draftConfig, 'query') : []))
const headerRows = computed<KvRow[]>(() => (t.value ? kvOf(t.value.draftConfig, 'headers') : []))
const body = computed(() => (t.value ? bodyOf(t.value.draftConfig) : null))

function setBodyMode(mode: BodyMode) {
  if (!t.value) return
  const b = bodyOf(t.value.draftConfig)
  b.mode = mode
  Object.assign(t.value.draftConfig, { body: b })
}

const rawText = computed({
  get: () => body.value?.raw.text ?? '',
  set: (v: string) => {
    if (!t.value) return
    const b = bodyOf(t.value.draftConfig)
    b.raw.text = v
    Object.assign(t.value.draftConfig, { body: b })
  },
})

const rawLang = computed<'json' | 'text'>({
  get: () => body.value?.raw.lang ?? 'json',
  set: (v: 'json' | 'text') => {
    if (!t.value) return
    const b = bodyOf(t.value.draftConfig)
    b.raw.lang = v
    Object.assign(t.value.draftConfig, { body: b })
  },
})

const langOptions: SelectOption[] = [
  { label: 'JSON', value: 'json' },
  { label: 'Text', value: 'text' },
]

/* ---------- binary 模式 ---------- */

const binaryPath = computed({
  get: () => body.value?.binary.path ?? '',
  set: (v: string) => {
    if (!t.value) return
    const b = bodyOf(t.value.draftConfig)
    b.binary.path = v
    Object.assign(t.value.draftConfig, { body: b })
  },
})

async function pickBinaryFile() {
  const { open } = await import('@tauri-apps/plugin-dialog')
  const picked = await open({ multiple: false, title: '选择要上传的文件' })
  if (typeof picked === 'string') binaryPath.value = picked
}

/* ---------- Schema / Beautify（Postman 对齐） ---------- */

const showSchema = ref(false)
const schemaLines = ref<string[]>([])
const jsonError = ref('')

function toggleSchema() {
  if (!isJsonBody.value) return
  if (showSchema.value) {
    showSchema.value = false
    return
  }
  try {
    schemaLines.value = inferSchemaLines(JSON.parse(rawText.value || 'null'))
    jsonError.value = ''
    showSchema.value = true
  } catch {
    jsonError.value = 'JSON 解析失败，无法生成 Schema'
    showSchema.value = false
  }
}

function onBeautify() {
  const r = beautifyJson(rawText.value)
  if (r.ok) {
    rawText.value = r.result
    jsonError.value = ''
    message.success('已美化 JSON')
  } else {
    jsonError.value = `JSON 解析失败：${r.error}`
  }
}

const isJsonBody = computed(() => rawLang.value === 'json')

/* ---------- 发送 / 取消（HTTP）· SSE 流式 ---------- */

const resp = computed(() => (t.value ? tabs.responseOf(t.value.requestId) : null))
const sending = computed(() => resp.value?.loading ?? false)
const sse = computed(() => (t.value && isSse.value ? tabs.sseOf(t.value.requestId) : null))
const sseBusy = computed(() => sse.value?.connected || sse.value?.opening || false)
const canSend = computed(() => {
  if (!t.value) return false
  if (isGrpc.value) return grpcCanSend.value
  return !!String(t.value.draftConfig.url ?? '').trim()
})

const sendLabel = computed(() => {
  if (isGrpc.value) return grpcBusy.value ? 'Cancel' : 'Send'
  if (isSse.value) return sseBusy.value ? '关闭连接' : 'Send'
  return sending.value ? 'Cancel' : 'Send'
})

function onSendClick() {
  if (!t.value) return
  if (isGrpc.value) {
    if (grpcBusy.value) tabs.cancelActive()
    else void tabs.grpcInvokeActive().catch((e: unknown) => message.error(String(e)))
    return
  }
  if (isSse.value) {
    if (sseBusy.value) tabs.stopSseActive()
    else void tabs.startSseActive().catch((e: unknown) => message.error(String(e)))
    return
  }
  if (sending.value) {
    tabs.cancelActive()
    return
  }
  void tabs
    .sendActive()
    .then(() => void refreshCredentialView())
    .catch((e: unknown) => message.error(String(e)))
}

async function onCopyCurl() {
  if (!t.value || isGrpc.value) return
  try {
    const cmd = await tabs.copyCurlActive()
    await window.navigator.clipboard.writeText(cmd)
    message.success('已复制为 curl（实际发送语义）')
  } catch (e) {
    message.error(String(e))
  }
}

/* ---------- curl 粘贴识别 ---------- */

function onUrlPaste(e: ClipboardEvent) {
  const text = e.clipboardData?.getData('text')?.trim() ?? ''
  if (!looksLikeCurl(text)) return
  e.preventDefault()
  try {
    const p = parseCurl(text)
    if (!p.url) return
    if (t.value) Object.assign(t.value.draftConfig, configFromCurl(p))
    message.success('已识别 curl 并填充请求')
  } catch {
    message.error('curl 解析失败')
  }
}

/* ---------- 请求级设置 ---------- */

const reqSettings = computed(() => (t.value ? settingsOf(t.value.draftConfig) : null))

function patchSt(patch: Parameters<typeof patchSettings>[1]) {
  if (t.value) patchSettings(t.value.draftConfig, patch)
}

/* ---------- 凭证（阶段 C） ---------- */

const cred = computed(() => t.value?.draftCred ?? null)
const isCredSource = computed(() => cred.value?.enabled === true)
const credInfo = ref<StoredCredential | null>(null)
const injPrev = ref<InjectionDto | null>(null)

function setCredEnabled(on: boolean) {
  if (!t.value) return
  t.value.draftCred = on ? defaultCredConfig() : null
}

async function refreshCredentialView() {
  const tab = t.value
  if (!tab) return
  try {
    injPrev.value = await invoke<InjectionDto>('preview_injection', { requestId: tab.requestId })
  } catch {
    injPrev.value = null
  }
  if (tab.draftCred?.enabled) {
    try {
      credInfo.value = await invoke<StoredCredential | null>('get_credential_info', {
        requestId: tab.requestId,
      })
    } catch {
      credInfo.value = null
    }
  } else {
    credInfo.value = null
  }
}

watch(
  () => [t.value?.requestId, resp.value?.dto],
  () => void refreshCredentialView(),
  { immediate: true },
)

function fmtObtained(ts?: number | null): string {
  if (!ts) return ''
  const mins = Math.max(0, Math.round((Date.now() - ts) / 60000))
  if (mins < 1) return '刚刚'
  if (mins < 60) return `${mins} 分钟前`
  const hours = Math.round(mins / 60)
  if (hours < 24) return `${hours} 小时前`
  return new Date(ts).toLocaleString('zh-CN', { hour12: false })
}

const injBadge = computed(() => {
  const k = injPrev.value?.kind
  if (isCredSource.value) return { color: '#f5ba1e', text: '凭证源' }
  if (k === 'plan') return { color: '#3fb56e', text: '将注入凭证' }
  if (k === 'missing' || k === 'ambiguous') return { color: '#d97706', text: '凭证缺失' }
  return null
})

/* ---------- gRPC（阶段 D） ---------- */

const grpcEndpoint = computed({
  get: () => String(t.value?.draftConfig.endpoint ?? ''),
  set: (v: string) => {
    if (t.value) Object.assign(t.value.draftConfig, { endpoint: v })
  },
})
const grpcTls = computed({
  get: () => Boolean(t.value?.draftConfig.tls),
  set: (v: boolean) => {
    if (t.value) Object.assign(t.value.draftConfig, { tls: v })
  },
})
/** gRPC 自定义 CA 证书（PEM）：自签名服务端时粘贴，追加到系统信任根 */
const grpcCaPem = computed({
  get: () => String(t.value?.draftConfig.caPem ?? ''),
  set: (v: string) => {
    if (t.value) Object.assign(t.value.draftConfig, { caPem: v })
  },
})
const grpcProto = computed({
  get: () => String((t.value?.draftConfig.proto as { content?: string } | undefined)?.content ?? ''),
  set: (v: string) => {
    if (!t.value) return
    const p = (t.value.draftConfig.proto as { content?: string } | undefined) ?? {}
    p.content = v
    Object.assign(t.value.draftConfig, { proto: p })
  },
})
const grpcService = computed({
  get: () => String(t.value?.draftConfig.service ?? ''),
  set: (v: string) => {
    if (t.value) Object.assign(t.value.draftConfig, { service: v })
  },
})
const grpcMethod = computed({
  get: () => String(t.value?.draftConfig.method ?? ''),
  set: (v: string) => {
    if (t.value) Object.assign(t.value.draftConfig, { method: v })
  },
})
const grpcMetaRows = computed<KvRow[]>(
  () => (t.value ? ((t.value.draftConfig.metadata ?? []) as KvRow[]) : []),
)
const grpcBody = computed({
  get: () => String(t.value?.draftConfig.bodyJson ?? '{}'),
  set: (v: string) => {
    if (t.value) Object.assign(t.value.draftConfig, { bodyJson: v })
  },
})

const svcList = ref<{ name: string; methods: string[] }[]>([])
const svcOptions = computed<SelectOption[]>(() => svcList.value.map(s => ({ label: s.name, value: s.name })))
const grpcMethodOptions = computed<SelectOption[]>(() =>
  svcList.value
    .find(s => s.name === grpcService.value)
    ?.methods.map(m => ({ label: m, value: m })) ?? [],
)

async function onParseProto() {
  if (!grpcProto.value.trim()) {
    message.error('请先粘贴 proto 内容')
    return
  }
  try {
    svcList.value = await tabs.parseGrpcServices(grpcProto.value)
    message.success(`解析到 ${svcList.value.length} 个服务`)
  } catch (e) {
    message.error(String(e))
  }
}

const grpc = computed(() => (t.value && isGrpc.value ? tabs.grpcOf(t.value.requestId) : null))
const grpcBusy = computed(() => grpc.value?.loading ?? false)
const grpcCanSend = computed(
  () =>
    !!t.value &&
    !!grpcEndpoint.value.trim() &&
    !!grpcProto.value.trim() &&
    !!grpcService.value &&
    !!grpcMethod.value,
)

/* ---------- 请求 / 响应分栏（可拖，比例记住） ---------- */
const REQ_SPLIT_KEY = 'liteinvoke.split.request'
const reqSplit = ref<number>(Number(localStorage.getItem(REQ_SPLIT_KEY)) || 0.5)
function onReqSplit(v: number | string) {
  const n = typeof v === 'number' ? v : parseFloat(String(v)) / 100
  if (!Number.isNaN(n)) {
    reqSplit.value = n
    localStorage.setItem(REQ_SPLIT_KEY, String(n))
  }
}

/* ---------- 保存（Postman 式分裂按钮：主保存 + 另存为下拉） ---------- */

const saveOptions: DropdownOption[] = [{ label: '另存为…', key: 'saveas' }]

function onSaveMenu(key: string) {
  if (key === 'saveas') void onSaveAs()
}

/* ---------- 保存 ---------- */

async function onSave() {
  if (!t.value) return
  try {
    await tabs.saveActive()
    message.success('已保存')
    void refreshCredentialView()
  } catch (e) {
    message.error(String(e))
  }
}

async function onSaveAs() {
  if (!t.value) return
  const name = await promptName({
    title: '另存为新请求',
    initial: `${t.value.draftName} 副本`,
    okText: '另存',
  })
  if (!name) return
  try {
    await tabs.saveAsActive(name)
    message.success('已另存为新请求')
  } catch (e) {
    message.error(String(e))
  }
}
</script>

<template>
  <div class="editor">
    <template v-if="t">
      <div class="editor-head">
        <n-dropdown trigger="click" :options="typeOptions" @select="onTypeSelect">
          <n-tag size="small" round class="type-tag" :bordered="true">{{ typeInfo.label }}</n-tag>
        </n-dropdown>
        <n-input
          v-model:value="t.draftName"
          class="name-input"
          placeholder="请求名称（回车保存）"
          :title="breadcrumb"
          @keydown.enter.prevent="onSave"
        />
        <span
          v-if="injBadge"
          class="inj-badge"
          :style="{ color: injBadge.color, background: injBadge.color + '1a' }"
          :title="injPrev?.reason ?? ''"
        >
          {{ injBadge.text }}
        </span>
        <n-tag v-if="dirty" size="small" type="warning" :bordered="false" class="dirty-tag">
          未保存
        </n-tag>
        <div class="head-spacer" />
        <div class="save-group">
          <n-tooltip>
            <template #trigger>
              <n-button
                size="small"
                class="save-main"
                :disabled="!dirty"
                @click="onSave"
              >
                <template #icon>
                  <n-icon :size="14"><SaveOutline /></n-icon>
                </template>
                保存 ⌘S
              </n-button>
            </template>
            {{ dirty ? '保存修改（更新当前请求）' : '没有未保存的修改' }}
          </n-tooltip>
          <n-dropdown trigger="click" :options="saveOptions" size="small" @select="onSaveMenu">
            <n-button size="small" class="save-caret" :disabled="false">
              <template #icon>
                <n-icon :size="12"><ChevronDownOutline /></n-icon>
              </template>
            </n-button>
          </n-dropdown>
        </div>
      </div>

      <div v-if="!isGrpc" class="req-line">
        <n-select
          :value="methodValue"
          :options="methodOptions"
          :render-label="renderMethodLabel"
          size="medium"
          class="method-select"
          @update:value="(v: string) => (methodValue = v)"
        />
        <n-input
          :value="urlValue"
          size="medium"
          class="url-input"
          placeholder="输入 URL 或粘贴 curl 文本（自动识别）"
          clearable
          :input-props="{ spellcheck: false }"
          @update:value="(v: string) => (urlValue = v)"
          @paste="onUrlPaste"
        />
        <n-tooltip>
          <template #trigger>
            <n-button quaternary size="medium" class="icon-tool" title="复制为 curl（实际发送语义）" @click="onCopyCurl">
              <n-icon :size="16"><TerminalOutline /></n-icon>
            </n-button>
          </template>
          复制为 curl（含启用中的参数与请求体）
        </n-tooltip>
        <n-tooltip>
          <template #trigger>
            <n-button
              size="medium"
              :type="sending || sseBusy ? 'warning' : 'primary'"
              class="send-btn"
              :disabled="!sending && !sseBusy && !canSend"
              @click="onSendClick"
            >
              {{ sendLabel }}
            </n-button>
          </template>
          {{
            sending
              ? '点击取消本次发送'
              : isGrpc
                ? '调用一元方法（proto 需先解析出 Service/Method）'
                : isSse
                  ? sseBusy
                    ? '点击关闭 SSE 连接'
                    : '建立 SSE 连接；支持 POST + Body 的流式接口'
                  : 'Enter URL 后发送；粘贴 curl 自动识别'
          }}
        </n-tooltip>
      </div>

      <n-split
        direction="vertical"
        class="editor-split"
        :size="reqSplit"
        :min="0.18"
        :max="0.85"
        @update:size="onReqSplit"
      >
        <template #1>
        <div class="req-pane">
      <div v-if="!isGrpc" class="editor-tabs">
        <n-tabs v-model:value="activePane" type="line" size="small">
          <n-tab-pane name="params" :tab="`Params${queryRows.filter(r => r.enabled && r.key).length ? ' (' + queryRows.filter(r => r.enabled && r.key).length + ')' : ''}`">
            <KvTable :rows="queryRows" empty-hint="查询参数会自动拼接到 URL" />
          </n-tab-pane>
          <n-tab-pane name="headers" :tab="`Headers${headerRows.filter(r => r.enabled && r.key).length ? ' (' + headerRows.filter(r => r.enabled && r.key).length + ')' : ''}`">
            <KvTable :rows="headerRows" />
          </n-tab-pane>
          <n-tab-pane name="body" tab="Body">
            <div class="body-toolbar">
              <div class="body-modes">
                <span
                  v-for="m in BODY_MODES"
                  :key="m"
                  class="body-mode"
                  :class="{ active: body?.mode === m }"
                  @click="setBodyMode(m)"
                >
                  <span class="radio-dot" />{{ m }}
                </span>
              </div>
              <template v-if="body?.mode === 'raw'">
                <n-select
                  :value="rawLang"
                  :options="langOptions"
                  size="tiny"
                  class="lang-select"
                  @update:value="(v: 'json' | 'text') => (rawLang = v)"
                />
                <button
                  class="resp-view-btn"
                  :class="{ active: showSchema }"
                  :disabled="!isJsonBody"
                  title="查看当前 JSON 的结构树"
                  @click="toggleSchema"
                >
                  Schema
                </button>
                <button
                  class="resp-view-btn beautify"
                  :disabled="!isJsonBody"
                  title="格式化 JSON（2 空格缩进）"
                  @click="onBeautify"
                >
                  Beautify
                </button>
              </template>
              <div class="head-spacer" />
            </div>
            <div v-if="jsonError" class="json-error">{{ jsonError }}</div>
            <CodeEditor
              v-if="body?.mode === 'raw' && !(showSchema && isJsonBody)"
              v-model="rawText"
              :lang="rawLang"
            />
            <pre v-if="body?.mode === 'raw' && showSchema && isJsonBody" class="schema-view">{{ schemaLines.join('\n') }}</pre>
            <KvTable v-if="body?.mode === 'urlencoded'" :rows="body.urlencoded" />
            <KvTable v-else-if="body?.mode === 'formdata'" :rows="body.formdata" />
            <div v-else-if="body?.mode === 'binary'" class="binary-row">
              <n-input
                :value="binaryPath"
                size="small"
                readonly
                placeholder="选择要上传的本地文件（按文件扩展名推断 Content-Type）"
              />
              <n-button size="small" @click="pickBinaryFile">选择文件…</n-button>
              <n-button v-if="binaryPath" size="small" quaternary @click="binaryPath = ''">清除</n-button>
            </div>
            <div v-if="body?.mode === 'none'" class="body-none-hint">该请求不携带请求体</div>
          </n-tab-pane>
          <n-tab-pane name="cred" tab="凭证">
            <div v-if="t" class="cred-pane">
              <div class="cred-top">
                <n-switch
                  :value="isCredSource"
                  size="small"
                  @update:value="(v: boolean) => setCredEnabled(v)"
                />
                <span class="cred-title">标记为凭证源（登录请求）</span>
                <span v-if="isCredSource && cred" class="cred-src-note">
                  作用范围：{{ cred.scope === 'folder' ? '当前文件夹（含子文件夹）' : '整个集合' }}
                </span>
              </div>
              <template v-if="cred">
                <div class="cred-field">
                  <label>作用范围</label>
                  <n-radio-group
                    :value="cred.scope"
                    size="small"
                    @update:value="(v: 'folder' | 'collection') => (cred!.scope = v)"
                  >
                    <n-radio-button value="folder">当前文件夹</n-radio-button>
                    <n-radio-button value="collection">整个集合</n-radio-button>
                  </n-radio-group>
                </div>
                <div class="cred-field">
                  <label>提取 Token</label>
                  <n-switch
                    :value="cred.token.enabled"
                    size="small"
                    @update:value="(v: boolean) => (cred!.token.enabled = v)"
                  />
                </div>
                <template v-if="cred.token.enabled">
                  <div class="cred-field">
                    <label>响应字段路径</label>
                    <n-input
                      v-model:value="cred.token.jsonPath"
                      size="small"
                      placeholder="data.token 或 data.items[0].token"
                      :input-props="{ spellcheck: false }"
                    />
                  </div>
                  <div class="cred-field">
                    <label>注入 Header 名</label>
                    <n-input
                      v-model:value="cred.token.headerName"
                      size="small"
                      placeholder="Authorization / X-Token / token"
                      :input-props="{ spellcheck: false }"
                    />
                  </div>
                  <div class="cred-field">
                    <label>Header 模板</label>
                    <n-input
                      v-model:value="cred.token.template"
                      size="small"
                      placeholder="Bearer {{ '{' }}{token}}}"
                      :input-props="{ spellcheck: false }"
                    />
                  </div>
                </template>
                <div class="cred-field">
                  <label>收集 Cookie</label>
                  <n-switch
                    :value="cred.cookies.enabled"
                    size="small"
                    @update:value="(v: boolean) => (cred!.cookies.enabled = v)"
                  />
                </div>
                <div v-if="isCredSource" class="cred-status">
                  凭证状态：
                  <span v-if="credInfo?.obtainedAt" style="color: #3fb56e">
                    有效（获取于 {{ fmtObtained(credInfo.obtainedAt) }}）
                  </span>
                  <span v-else style="color: #d97706">缺失（发送本请求成功后自动捕获）</span>
                </div>
              </template>
              <div v-if="!isCredSource && injPrev" class="inj-preview">
                <template v-if="injPrev.kind === 'plan'">
                  <span style="color: #3fb56e">✅ 发送时将自动注入凭证：来自「{{ injPrev.sourceName }}」</span>
                  <span v-if="injPrev.headerName" class="inj-detail">Header: {{ injPrev.headerName }}</span>
                  <span class="inj-detail">Cookie: {{ injPrev.cookieApplied ? '是（同域名）' : '否' }}</span>
                </template>
                <span v-else-if="injPrev.kind === 'missing'" style="color: #d97706">
                  ⚠️ 未注入：{{ injPrev.reason }}
                </span>
                <span v-else-if="injPrev.kind === 'ambiguous'" style="color: #d97706">
                  ⚠️ {{ injPrev.reason }}
                </span>
                <span v-else style="color: #9ca3af">（范围内无匹配凭证源，不注入）</span>
              </div>
              <p class="cred-note">修改后记得 ⌘S 保存；注入只补缺失的 Header，手写同名头优先。</p>
            </div>
          </n-tab-pane>
          <n-tab-pane name="settings" tab="设置">
            <div v-if="reqSettings" class="settings-grid">
              <label>超时（毫秒）</label>
              <n-input-number
                :value="reqSettings.timeoutMs"
                size="small"
                :min="1000"
                :max="600000"
                :step="1000"
                @update:value="(v: number | null) => patchSt({ timeoutMs: v ?? 30000 })"
              />
              <label>跟随重定向</label>
              <n-switch
                :value="reqSettings.followRedirects"
                size="small"
                @update:value="(v: boolean) => patchSt({ followRedirects: v })"
              />
              <label>校验 TLS 证书</label>
              <n-switch
                :value="reqSettings.verifyTls"
                size="small"
                @update:value="(v: boolean) => patchSt({ verifyTls: v })"
              />
              <label>代理</label>
              <n-radio-group
                :value="reqSettings.proxyMode"
                size="small"
                @update:value="(v: 'system' | 'none' | 'custom') => patchSt({ proxyMode: v })"
              >
                <n-radio-button value="system">跟随系统</n-radio-button>
                <n-radio-button value="none">不使用</n-radio-button>
                <n-radio-button value="custom">自定义</n-radio-button>
              </n-radio-group>
              <template v-if="reqSettings.proxyMode === 'custom'">
                <label>代理地址</label>
                <n-input
                  :value="reqSettings.proxyUrl"
                  size="small"
                  placeholder="http://127.0.0.1:7897 或 socks5://…"
                  @update:value="(v: string) => patchSt({ proxyUrl: v })"
                />
              </template>
              <p class="settings-note">设置随请求保存（保存后才持久化）；SSE 不受超时限制。</p>
            </div>
          </n-tab-pane>
        </n-tabs>
      </div>

      <div v-if="isGrpc && t" class="grpc-pane">
        <div class="grpc-row">
          <n-input
            :value="grpcEndpoint"
            size="small"
            placeholder="endpoint：localhost:50051（勿带 http:// 前缀）"
            :input-props="{ spellcheck: false }"
            @update:value="(v: string) => (grpcEndpoint = v)"
          />
          <span class="grpc-tls-label">TLS</span>
          <n-switch
            :value="grpcTls"
            size="small"
            @update:value="(v: boolean) => (grpcTls = v)"
          />
        </div>
        <div v-if="grpcTls" class="grpc-ca-block">
          <div class="grpc-label">自定义 CA 证书（PEM，可选：自签名服务端时粘贴，追加到系统信任根）</div>
          <n-input
            :value="grpcCaPem"
            type="textarea"
            :rows="4"
            class="raw-body"
            placeholder="-----BEGIN CERTIFICATE-----&#10;...&#10;-----END CERTIFICATE-----"
            :input-props="{ spellcheck: false }"
            @update:value="(v: string) => (grpcCaPem = v)"
          />
        </div>
        <div class="grpc-label">proto（内容随请求保存，随集合同步/导出）</div>
        <n-input
          :value="grpcProto"
          type="textarea"
          :rows="6"
          class="raw-body"
          placeholder="syntax = &#10;proto3&quot;; … 粘贴 .proto 内容（imports 相对同目录，well-known types 自动可用）"
          :input-props="{ spellcheck: false }"
          @update:value="(v: string) => (grpcProto = v)"
        />
        <div class="grpc-row" style="margin-top: 8px">
          <n-button size="small" @click="onParseProto">解析服务</n-button>
          <n-select
            :value="grpcService"
            :options="svcOptions"
            size="small"
            class="grpc-select"
            placeholder="Service"
            filterable
            @update:value="(v: string) => (grpcService = v)"
          />
          <n-select
            :value="grpcMethod"
            :options="grpcMethodOptions"
            size="small"
            class="grpc-select"
            placeholder="Method"
            @update:value="(v: string) => (grpcMethod = v)"
          />
        </div>
        <div class="grpc-label">Metadata（凭证注入同样作用于 metadata）</div>
        <KvTable :rows="grpcMetaRows" />
        <div class="grpc-label">请求体 JSON</div>
        <CodeEditor v-model="grpcBody" lang="json" height="160px" />
      </div>

        </div>
        </template>
        <template #2>
          <ResponsePanel v-if="t" :request-id="t.requestId" :req-type="t.draftType" />
        </template>
      </n-split>
    </template>
    <div v-else class="editor-empty" @dblclick="onEmptyDblclick">
      <div class="welcome">
        <div class="welcome-mark">
          <n-icon :size="26"><PulseOutline /></n-icon>
        </div>
        <div class="welcome-title">LiteInvoke</div>
        <div class="welcome-sub">本地优先的 API 调试工作台 · HTTP / SSE 流式 / gRPC</div>
        <div class="welcome-actions">
          <n-button type="primary" @click="quickNew()">
            <template #icon><n-icon :size="15"><Add /></n-icon></template>
            新建请求
          </n-button>
          <n-button @click="showCurlImport = true">导入 curl</n-button>
          <n-button @click="showPostmanImport = true">导入 Postman</n-button>
        </div>
        <div class="welcome-hint">双击标签栏或任意空白区域可快速新建 · 数据存本机</div>
      </div>
      <ImportCurl v-model:show="showCurlImport" />
      <ImportPostman v-model:show="showPostmanImport" />
    </div>
  </div>
</template>
