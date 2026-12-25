<script setup lang="ts">
import { Add, ArchiveOutline, ChevronForwardOutline, CodeSlashOutline, CopyOutline, FolderOpenOutline, FlashOutline, PencilOutline, TrashOutline } from '@vicons/ionicons5'
import {
  NButton,
  NDropdown,
  NIcon,
  NInput,
  NTree,
  type DropdownOption,
  type TreeOption,
} from 'naive-ui'
import { computed, h, nextTick, onMounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { promptName, promptMove } from '../composables/prompts'
import { confirmNear } from '../composables/confirmNear'
import { uiMessage } from '../composables/ui'
import { useEnvStore, type EnvItem } from '../stores/env'
import { useTabsStore } from '../stores/tabs'
import { useTreeStore } from '../stores/tree'
import {
  defaultConfig,
  normalizeRequestConfig,
  type NodeDto,
  type RequestRecord,
  type RequestType,
} from '../types'
import ImportCurl from './ImportCurl.vue'
import ImportPostman from './ImportPostman.vue'
import CollectionHeadersModal from './CollectionHeadersModal.vue'
import EnvModal from './EnvModal.vue'

const tree = useTreeStore()
const tabs = useTabsStore()
const env = useEnvStore()
const message = uiMessage()

type LitreeNode = TreeOption & {
  kind: 'collection' | 'folder' | 'request'
  refId: string
  reqType?: RequestType
  credSource?: boolean
  collectionId: string
  parentId: string | null
}

function mapNodes(
  nodes: NodeDto[],
  collectionId: string,
  parentId: string | null,
): TreeOption[] {
  return nodes.map(n => {
    const opt: LitreeNode = {
      key: `${n.kind === 'folder' ? 'f' : 'r'}:${n.id}`,
      label: n.name,
      kind: n.kind,
      refId: n.id,
      reqType: n.reqType,
      credSource: n.credSource,
      collectionId,
      parentId,
      isLeaf: n.kind === 'request',
    }
    if (n.kind === 'folder') opt.children = mapNodes(n.children, collectionId, n.id)
    return opt
  })
}

const data = computed<TreeOption[]>(() =>
  tree.collections.map(c => {
    const opt: LitreeNode = {
      key: `c:${c.id}`,
      label: c.name,
      kind: 'collection',
      refId: c.id,
      collectionId: c.id,
      parentId: null,
      isLeaf: false,
    }
    opt.children = mapNodes(c.children, c.id, null)
    return opt
  }),
)

/* 展开状态：跨树重建保持（数据每次 CRUD 后全量刷新） */
const expandedKeys = ref<string[]>([])
let initializedExpand = false

watch(data, d => {
  if (!initializedExpand && d.length > 0) {
    expandedKeys.value = collectKeys(d)
    initializedExpand = true
  }
})

function collectKeys(opts: TreeOption[]): string[] {
  const out: string[] = []
  const walk = (list: TreeOption[]) => {
    for (const o of list) {
      out.push(String(o.key))
      if (o.children) walk(o.children)
    }
  }
  walk(opts)
  return out
}

function ensureExpanded(key: string) {
  if (!expandedKeys.value.includes(key)) expandedKeys.value.push(key)
}

const selectedKeys = ref<string[]>([])

/** 集合面板折叠状态（Postman 式 section header） */
const collectionsOpen = ref(true)
/** 环境面板折叠状态 + 编辑弹窗 */
const envOpen = ref(true)
const showEnvModal = ref(false)
const envEditId = ref<string | null>(null)

function openEnvModal(id: string | null) {
  envEditId.value = id
  showEnvModal.value = true
}

function delEnv(e: EnvItem, ev: MouseEvent) {
  confirmNear({
    title: '删除环境',
    content: `确定删除环境「${e.name}」？`,
    event: ev,
    onConfirm: () => env.remove(e.id),
  })
}

onMounted(() => {
  void env.load()
})

function onUpdateSelected(keys: string[]) {
  selectedKeys.value = keys
  tree.selectedKey = keys.length > 0 ? keys[0] : null
  if (keys.length === 0) return
  const key = keys[0]
  if (!key.startsWith('r:')) return
  void tabs.open(key.slice(2)).catch(e => message.error(String(e)))
}

/* ---------- 图标 / 类型徽标 ---------- */

/** 行前缀（对齐 Postman）：folder 图标 / method 色字；凭证源 ⚡ */
function renderPrefix({ option }: { option: TreeOption }) {
  const o = option as LitreeNode
  if (o.kind === 'collection') return null
  if (o.kind === 'folder') {
    return h(NIcon, { size: 14 }, { default: () => h(FolderOpenOutline) })
  }
  const color =
    o.reqType === 'grpc' ? '#2563eb' : o.reqType === 'sse' ? '#ca8a04' : '#6b7280'
  const chip = h('span', { class: 'req-chip', style: { color } }, (o.reqType ?? 'http').toUpperCase())
  if (o.credSource) {
    return h('span', { class: 'prefix-wrap' }, [
      chip,
      h(NIcon, { size: 12, class: 'cred-zap', title: '凭证源' }, { default: () => h(FlashOutline) }),
    ])
  }
  return chip
}

/** 行 hover 工具：集合/文件夹出「+」；请求出「复制 / 删除」（免右键） */
function renderSuffix({ option }: { option: TreeOption }) {
  const o = option as LitreeNode
  const toolBtn = (title: string, icon: typeof Add, onClick: (e: MouseEvent) => void) =>
    h(
      NButton,
      {
        size: 'tiny',
        quaternary: true,
        circle: true,
        class: 'row-add-btn',
        title,
        onClick: (e: MouseEvent) => {
          e.stopPropagation()
          onClick(e)
        },
      },
      { icon: () => h(NIcon, { size: 13 }, { default: () => h(icon) }) },
    )

  if (o.kind === 'request') {
    return h('div', { class: 'row-tools' }, [
      toolBtn('复制请求', CopyOutline, () => void duplicateRequest(o)),
      toolBtn('删除请求', TrashOutline, (e) => void deleteNode(o, { x: e.clientX, y: e.clientY })),
    ])
  }
  return toolBtn('新建请求', Add, () => void newRequestIn(o, 'http'))
}

async function duplicateRequest(o: LitreeNode) {
  try {
    const newId = await tree.duplicateRequest(o.refId)
    ensureExpanded(o.parentId ? `f:${o.parentId}` : `c:${o.collectionId}`)
    await tabs.open(newId)
  } catch (e) {
    message.error(String(e))
  }
}

/* ---------- 右键菜单 ---------- */

const showMenu = ref(false)
const menuX = ref(0)
const menuY = ref(0)
const menuOption = ref<LitreeNode | null>(null)
const showCurlImport = ref(false)
const showPostmanImport = ref(false)
/** 集合级请求头弹窗 */
const showHeadersModal = ref(false)
const headersTarget = ref<LitreeNode | null>(null)

function nodeProps({ option }: { option: TreeOption }) {
  return {
    onContextmenu(e: MouseEvent) {
      e.preventDefault()
      menuOption.value = option as LitreeNode
      showMenu.value = false
      void nextTick(() => {
        showMenu.value = true
        menuX.value = e.clientX
        menuY.value = e.clientY
      })
    },
  }
}

const menuOptions = computed<DropdownOption[]>(() => {
  const o = menuOption.value
  if (!o) return []
  if (o.kind === 'request') {
    return [
      { label: '重命名', key: 'rename' },
      { label: '移动到…', key: 'move' },
      { type: 'divider', key: 'd1' },
      { label: '删除', key: 'delete' },
    ]
  }
  return [
    { label: '新建 HTTP 请求', key: 'new-http' },
    { label: '新建 SSE 请求', key: 'new-sse' },
    { label: '新建 gRPC 请求', key: 'new-grpc' },
    { label: '新建文件夹', key: 'new-folder' },
    { type: 'divider', key: 'd1' },
    { label: '请求头…', key: 'coll-headers' },
    { label: '重命名', key: 'rename' },
    { type: 'divider', key: 'd2' },
    { label: '删除', key: 'delete' },
  ]
})

function onMenuSelect(key: string) {
  showMenu.value = false
  const o = menuOption.value
  if (!o) return
  switch (key) {
    case 'new-http':
      return void newRequestIn(o, 'http')
    case 'new-sse':
      return void newRequestIn(o, 'sse')
    case 'new-grpc':
      return void newRequestIn(o, 'grpc')
    case 'new-folder':
      return void newFolder(o)
    case 'coll-headers':
      headersTarget.value = o
      showHeadersModal.value = true
      return
    case 'rename':
      return void renameNode(o)
    case 'move':
      return void moveNode(o)
    case 'delete':
      return void deleteNode(o, { x: menuX.value, y: menuY.value })
  }
}

/* ---------- 增删改动作 ---------- */

/** 在指定集合/文件夹内一键创建请求（免右键、免命名，直接建「新建请求」并打开） */
async function newRequestIn(o: LitreeNode, type: RequestType) {
  try {
    const folderId = o.kind === 'folder' ? o.refId : null
    const id = await tree.createRequest({
      collectionId: o.collectionId,
      folderId,
      reqType: type,
      name: '新建请求',
      configJson: defaultConfig(type),
    })
    ensureExpanded(o.kind === 'folder' ? `f:${o.refId}` : `c:${o.collectionId}`)
    await tabs.open(id)
  } catch (e) {
    message.error(String(e))
  }
}

/** 侧栏「+」/ 空态：落点 = 树选中位置 → 默认集合 → 自动建默认集合 */
async function quickCreateSmart(type: RequestType = 'http') {
  try {
    const { id, collectionId, folderId } = await tree.createRequestSmart({ type })
    ensureExpanded(`c:${collectionId}`)
    if (folderId) ensureExpanded(`f:${folderId}`)
    await tabs.open(id)
  } catch (e) {
    message.error(String(e))
  }
}

async function newCollection() {
  const name = await promptName({ title: '新建集合', initial: '新建集合', okText: '创建' })
  if (!name) return
  await tree.createCollection(name)
}

async function newFolder(o: LitreeNode) {
  const name = await promptName({ title: '新建文件夹', initial: '新建文件夹', okText: '创建' })
  if (!name) return
  await tree.createFolder(o.collectionId, o.kind === 'folder' ? o.refId : null, name)
  ensureExpanded(o.kind === 'folder' ? `f:${o.refId}` : `c:${o.collectionId}`)
}

async function renameNode(o: LitreeNode) {
  const name = await promptName({ title: '重命名', initial: String(o.label ?? ''), okText: '保存' })
  if (!name || name === o.label) return
  if (o.kind === 'collection') {
    await tree.renameCollection(o.refId, name)
  } else if (o.kind === 'folder') {
    await tree.renameFolder(o.refId, name)
  } else {
    await tree.renameRequest(o.refId, name)
    tabs.syncExternalRename(o.refId, name)
  }
}

async function moveNode(o: LitreeNode) {
  if (o.kind !== 'request') return
  const folderId = await promptMove(o.refId, o.collectionId)
  if (folderId === null) return
  await tree.moveRequest(o.refId, folderId === '' ? null : folderId)
  message.success('已移动')
}

/** 删除树节点：确认卡片锚在触发点旁（零鼠标移动）；空请求免确认直接删 */
async function deleteNode(o: LitreeNode, at?: { x: number; y: number }) {
  const label = String(o.label ?? '')
  const anchor = at ?? { x: menuX.value, y: menuY.value }
  if (o.kind === 'collection') {
    confirmNear({
      title: '删除集合',
      content: `确定删除集合「${label}」及其全部内容？`,
      at: anchor,
      onConfirm: async () => {
        const affected = tabs.tabs
          .filter(t => t.saved.collectionId === o.refId)
          .map(t => t.requestId)
        await tree.deleteCollection(o.refId)
        for (const id of affected) tabs.close(id)
      },
    })
  } else if (o.kind === 'folder') {
    confirmNear({
      title: '删除文件夹',
      content: `「${label}」内的请求将一并删除，确定？`,
      at: anchor,
      onConfirm: () => tree.deleteFolder(o.refId),
    })
  } else {
    if (!(await requestHasContent(o.refId))) {
      await tree.deleteRequest(o.refId)
      return
    }
    confirmNear({
      title: '删除请求',
      content: `确定删除请求「${label}」？`,
      at: anchor,
      onConfirm: () => tree.deleteRequest(o.refId),
    })
  }
}

/** 请求有没有值得确认的内容：默认名 + 默认模板配置 + 无凭证 = 空请求 */
async function requestHasContent(refId: string): Promise<boolean> {
  try {
    const rec = await invoke<RequestRecord>('get_request', { id: refId })
    if (rec.name && rec.name !== '新建请求') return true
    if (rec.credentialJson) return true
    return (
      JSON.stringify(normalizeRequestConfig(rec.configJson)) !==
      JSON.stringify(normalizeRequestConfig(defaultConfig(rec.type)))
    )
  } catch {
    return true // 读不到按有内容处理，宁可多确认
  }
}

/* ---------- 拖拽排序（MVP：同层级同类节点） ---------- */

/** 拖放规则：before/after = 同层级同类排序（原有）；inside = 请求入文件夹/集合、文件夹入集合顶层 */
function allowDrop({
  node,
  dropPosition,
}: {
  node: TreeOption
  dropPosition: 'before' | 'inside' | 'after'
}) {
  if (dropPosition !== 'inside') return true
  const t = node as LitreeNode
  // inside 的目标只能是集合或文件夹（请求没有子级）
  if (t.kind === 'request') return false
  return true
}

async function onDrop({
  node,
  dragNode,
  dropPosition,
}: {
  node: TreeOption
  dragNode: TreeOption
  dropPosition: 'before' | 'inside' | 'after'
}) {
  const d = dragNode as LitreeNode
  const t = node as LitreeNode
  /* inside：移动语义（支持跨集合） */
  if (dropPosition === 'inside') {
    // 树刷新竞态防护：load() 期间引用的节点可能已被重建，强制重试
    if (tree.loading) {
      message.warning('数据刷新中，请松手后重试')
      return
    }
    try {
      if (d.kind === 'request' && t.kind === 'folder') {
        await tree.moveRequest(d.refId, t.refId, t.collectionId)
        ensureExpanded(String(t.key))
        message.success(d.collectionId === t.collectionId ? '已移动' : '已移动到目标集合')
      } else if (d.kind === 'request' && t.kind === 'collection') {
        await tree.moveRequest(d.refId, null, t.refId)
        ensureExpanded(String(t.key))
        message.success(d.collectionId === t.refId ? '已移动' : '已移动到目标集合')
      } else if (d.kind === 'folder' && t.kind === 'collection') {
        await tree.moveFolder(d.refId, null, t.refId)
        ensureExpanded(String(t.key))
        message.success(d.collectionId === t.refId ? '已移动' : '已移动到目标集合')
      } else if (d.kind === 'folder' && t.kind === 'folder') {
        if (d.refId === t.refId) return
        await tree.moveFolder(d.refId, t.refId, t.collectionId)
        ensureExpanded(String(t.key))
        message.success(d.collectionId === t.collectionId ? '已移动' : '已移动到目标集合')
      } else {
        message.warning('集合不支持拖拽移动')
      }
    } catch (e) {
      message.error(String(e))
    }
    return
  }
  if (d.kind === 'collection' || t.kind === 'collection') return
  if (d.kind !== t.kind || d.parentId !== t.parentId || d.collectionId !== t.collectionId) {
    message.warning('仅支持同层级同类节点排序；跨层级请直接拖入目标文件夹')
    return
  }
  const sib = tree.siblingsOf(d.refId)
  if (!sib) return
  const ids = sib.ids.filter(id => id !== d.refId)
  let targetIdx = ids.indexOf(t.refId)
  if (targetIdx < 0) return
  if (dropPosition === 'after') targetIdx += 1
  ids.splice(targetIdx, 0, d.refId)
  try {
    await tree.reorder(d.kind, d.collectionId, d.parentId, ids)
  } catch (e) {
    message.error(String(e))
  }
}
</script>

<template>
  <div class="sidebar">
    <div class="sidebar-head">
      <div class="tools-row">
        <n-input v-model:value="tree.pattern" size="small" placeholder="搜索" clearable />
        <n-button quaternary size="small" title="新建请求" @click="quickCreateSmart()">
          <n-icon :size="16"><Add /></n-icon>
        </n-button>
        <n-button quaternary size="small" title="导入 curl" @click="showCurlImport = true">
          <n-icon :size="16"><CodeSlashOutline /></n-icon>
        </n-button>
        <n-button quaternary size="small" title="导入 Postman 集合" @click="showPostmanImport = true">
          <n-icon :size="16"><ArchiveOutline /></n-icon>
        </n-button>
      </div>
    </div>
    <div class="section-header" @click="collectionsOpen = !collectionsOpen">
      <n-icon :size="11" class="section-chev" :class="{ open: collectionsOpen }">
        <ChevronForwardOutline />
      </n-icon>
      <span>集合</span>
    </div>
    <div v-show="collectionsOpen" class="sidebar-tree">
      <n-tree
        v-if="tree.collections.length > 0"
        block-line
        ellipsis
        :indent="20"
        :data="data"
        :pattern="tree.pattern"
        selectable
        :selected-keys="selectedKeys"
        :expanded-keys="expandedKeys"
        draggable
        :allow-drop="allowDrop"
        key-field="key"
        label-field="label"
        children-field="children"
        :render-prefix="renderPrefix"
        :render-suffix="renderSuffix"
        :node-props="nodeProps"
        @update:selected-keys="onUpdateSelected"
        @update:expanded-keys="(keys: string[]) => (expandedKeys = keys)"
        @drop="onDrop"
      />
      <div v-else class="panel-empty">
        <div class="panel-empty-text">暂无集合</div>
        <n-button size="small" @click="newCollection">
          <template #icon>
            <n-icon :size="13"><Add /></n-icon>
          </template>
          新建集合
        </n-button>
      </div>
    </div>
    <div class="section-header" @click="envOpen = !envOpen">
      <n-icon :size="11" class="section-chev" :class="{ open: envOpen }">
        <ChevronForwardOutline />
      </n-icon>
      <span>环境</span>
      <span class="section-add" title="新建环境" @click.stop="openEnvModal(null)">＋</span>
    </div>
    <div v-show="envOpen" class="env-list">
      <div v-if="env.items.length === 0" class="env-empty">暂无环境（可选）</div>
      <div
        v-for="e in env.items"
        :key="e.id"
        class="env-row"
        :class="{ active: env.activeId === e.id }"
        :title="env.activeId === e.id ? '点击停用' : '点击启用该环境'"
        @click="env.setActive(env.activeId === e.id ? null : e.id)"
      >
        <span class="env-dot" />
        <span class="env-name">{{ e.name }}</span>
        <span class="env-tools">
          <n-button quaternary circle size="tiny" class="env-btn" title="编辑" @click.stop="openEnvModal(e.id)">
            <n-icon :size="12"><PencilOutline /></n-icon>
          </n-button>
          <n-button quaternary circle size="tiny" class="env-btn" title="删除" @click.stop="delEnv(e, $event)">
            <n-icon :size="12"><TrashOutline /></n-icon>
          </n-button>
        </span>
      </div>
    </div>
    <div class="sidebar-foot">
      <n-button v-if="tree.collections.length > 0" size="small" @click="newCollection">
        <template #icon>
          <n-icon :size="13"><Add /></n-icon>
        </template>
        新建集合
      </n-button>
    </div>
    <n-dropdown
      trigger="manual"
      :show="showMenu"
      :x="menuX"
      :y="menuY"
      placement="bottom-start"
      :options="menuOptions"
      @select="onMenuSelect"
      @clickoutside="showMenu = false"
    />
    <ImportCurl v-model:show="showCurlImport" />
    <ImportPostman v-model:show="showPostmanImport" />
    <CollectionHeadersModal
      v-model:show="showHeadersModal"
      :collection-id="headersTarget?.refId ?? ''"
      :collection-name="String(headersTarget?.label ?? '')"
    />
    <EnvModal v-model:show="showEnvModal" :edit-id="envEditId" />
  </div>
</template>
