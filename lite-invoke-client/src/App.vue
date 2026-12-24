<script setup lang="ts">
import {
  dateZhCN,
  NConfigProvider,
  NDialogProvider,
  NLayout,
  NLayoutContent,
  NLayoutSider,
  NMessageProvider,
  zhCN,
  type GlobalThemeOverrides,
} from 'naive-ui'
import { onBeforeUnmount, onMounted } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import MovePrompt from './components/MovePrompt.vue'
import ConfirmNearHost from './components/ConfirmNearHost.vue'
import NamePrompt from './components/NamePrompt.vue'
import RequestEditor from './components/RequestEditor.vue'
import SetupHolders from './components/SetupHolders.vue'
import Sidebar from './components/Sidebar.vue'
import StatusBar from './components/StatusBar.vue'
import TabBar from './components/TabBar.vue'
import { uiDialog, uiMessage } from './composables/ui'
import { useTabsStore } from './stores/tabs'
import { useTreeStore } from './stores/tree'

const tree = useTreeStore()
const tabs = useTabsStore()

/** Postman token 应用：橙 = 品牌/主 CTA；蓝 = 交互态（焦点环/checkbox），见 docs/postman-design-tokens.md */
const themeOverrides: GlobalThemeOverrides = {
  common: {
    primaryColor: '#ff6c37',
    primaryColorHover: '#ff8359',
    primaryColorPressed: '#d03e0a',
    primaryColorSuppl: '#ff6c37',
    borderRadius: '4px',
    fontSize: '12px',
    fontWeightStrong: '600',
  },
  Checkbox: {
    colorChecked: '#3a82e6',
    borderChecked: '#3a82e6',
  },
  Tabs: {
    tabFontSizeMedium: '12px',
    tabFontWeightActive: '600',
    tabGapMediumLine: '18px',
    tabGapSmallLine: '14px',
  },
  Card: {
    fontSizeSmall: '12px',
  },
  Input: {
    borderFocus: '#3a82e6',
    borderHover: '#9fc0fa',
    boxShadowFocus: '0 0 0 2px rgba(159, 192, 250, 0.45)',
  },
  Select: {
    peers: {
      InternalSelection: {
        borderFocus: '#3a82e6',
        borderHover: '#9fc0fa',
        boxShadowFocus: '0 0 0 2px rgba(159, 192, 250, 0.45)',
      },
    },
  },
}

let keyHandler: ((e: KeyboardEvent) => void) | null = null
let unlistenClose: (() => void) | null = null

async function quickSave() {
  if (!tabs.active) return
  try {
    await tabs.saveActive()
    uiMessage().success('已保存')
  } catch (e) {
    uiMessage().error(String(e))
  }
}

onMounted(async () => {
  keyHandler = (e: KeyboardEvent) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's') {
      e.preventDefault()
      void quickSave()
    }
  }
  window.addEventListener('keydown', keyHandler)

  const win = getCurrentWindow()
  unlistenClose = await win.onCloseRequested(async event => {
    if (tabs.dirtyCount > 0) {
      event.preventDefault()
      uiDialog().warning({
        title: '有未保存的修改',
        content: `${tabs.dirtyCount} 个标签页有未保存的修改，退出后将丢失。`,
        positiveText: '放弃修改并退出',
        negativeText: '取消',
        onPositiveClick: () => {
          void invoke('quit_app')
        },
      })
    } else {
      event.preventDefault()
      await tabs.flushPersist()
      void invoke('quit_app')
    }
  })

  await tree.loadDefaultCollectionId()
  await tree.load()
  await tabs.restore()
})

onBeforeUnmount(() => {
  if (keyHandler) window.removeEventListener('keydown', keyHandler)
  unlistenClose?.()
})
</script>

<template>
  <n-config-provider :theme-overrides="themeOverrides" :locale="zhCN" :date-locale="dateZhCN" style="height: 100%">
    <n-message-provider>
      <n-dialog-provider>
        <SetupHolders />
        <div class="app-column">
          <n-layout has-sider class="app-shell">
            <n-layout-sider
              bordered
              :width="280"
              :min-width="220"
              :max-width="360"
              :native-scrollbar="false"
            >
              <Sidebar />
            </n-layout-sider>
            <n-layout-content
              :native-scrollbar="false"
              :content-style="{ display: 'flex', flexDirection: 'column', height: '100%' }"
            >
              <TabBar />
              <div class="editor-pane">
                <RequestEditor />
              </div>
            </n-layout-content>
          </n-layout>
          <StatusBar />
        </div>
        <NamePrompt />
        <MovePrompt />
        <ConfirmNearHost />
      </n-dialog-provider>
    </n-message-provider>
  </n-config-provider>
</template>
