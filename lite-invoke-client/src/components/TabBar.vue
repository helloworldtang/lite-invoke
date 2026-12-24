<script setup lang="ts">
import { Add, SettingsOutline } from '@vicons/ionicons5'
import { NButton, NIcon, NTab, NTabs } from 'naive-ui'
import { ref } from 'vue'
import { confirmDanger, uiMessage } from '../composables/ui'
import { useTabsStore } from '../stores/tabs'
import { useTreeStore } from '../stores/tree'
import SettingsModal from './SettingsModal.vue'

const tabs = useTabsStore()
const tree = useTreeStore()
const showSettings = ref(false)

/** tab 栏「＋」/双击空白：新建请求。smart = 选中集合优先；default = 固定落默认集合（双击走这个） */
async function quickNew(target: 'smart' | 'default' = 'smart') {
  try {
    const { id } = await tree.createRequestSmart({ type: 'http', preferDefault: target === 'default' })
    await tabs.open(id)
  } catch (e) {
    uiMessage().error(String(e))
  }
}

/** 双击 tab 栏空白处 = 新建请求（对标浏览器新建标签页，固定落默认集合）；双击标签本身不触发 */
function onStripDblclick(e: MouseEvent) {
  const el = e.target as HTMLElement | null
  if (el?.closest('.n-tabs-tab')) return
  void quickNew('default')
}

function onClose(id: string | number) {
  const requestId = String(id)
  const t = tabs.tabs.find(x => x.requestId === requestId)
  if (!t) return
  if (tabs.isDirty(t)) {
    confirmDanger({
      title: '未保存的修改',
      content: `「${t.draftName}」有未保存的修改，关闭后将丢失。`,
      positiveText: '关闭',
      onPositiveClick: () => tabs.close(requestId),
    })
  } else {
    tabs.close(requestId)
  }
}
</script>

<template>
  <div class="tabbar">
    <div class="tabbar-row">
      <n-tabs
        v-if="tabs.tabs.length > 0"
        type="card"
        size="small"
        :value="tabs.activeId ?? undefined"
        closable
        class="tabbar-tabs"
        @close="onClose"
        @dblclick="onStripDblclick"
        @update:value="(v: string | number) => tabs.activate(String(v))"
      >
        <n-tab v-for="t in tabs.tabs" :key="t.requestId" :name="t.requestId">
          <span class="tab-label">
            <span v-if="tabs.isDirty(t)" class="dirty-dot" />
            {{ t.draftName || '未命名请求' }}
          </span>
        </n-tab>
      </n-tabs>
      <div v-else class="tabbar-empty" @dblclick="onStripDblclick" />
      <n-button quaternary size="small" title="新建请求" @click="quickNew()">
        <n-icon :size="15"><Add /></n-icon>
      </n-button>
      <n-button quaternary size="small" title="设置（云端登录等）" @click="showSettings = true">
        <n-icon :size="15"><SettingsOutline /></n-icon>
      </n-button>
    </div>
    <SettingsModal v-model:show="showSettings" />
  </div>
</template>

<style scoped>
.tabbar-row {
  display: flex;
  align-items: center;
  gap: 4px;
  padding-right: 6px;
}

.tabbar-tabs {
  flex: 1;
  min-width: 0;
}

/* 无标签时占满整条，双击空白新建才有落点 */
.tabbar-empty {
  flex: 1;
  height: 100%;
}
</style>
