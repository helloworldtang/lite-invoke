<script setup lang="ts">
import { NButton, NInput, NModal, NSelect, NSwitch, NTag } from 'naive-ui'
import { computed, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { getVersion } from '@tauri-apps/api/app'
import { check, type Update } from '@tauri-apps/plugin-updater'
import { describeUpdaterError } from '../lib/updaterError'
import { relaunch } from '@tauri-apps/plugin-process'
import { openUrl } from '@tauri-apps/plugin-opener'
import { confirmModal } from '../composables/confirmModal'
import { uiMessage } from '../composables/ui'
import { usePrefsStore } from '../stores/prefs'
import { useTreeStore } from '../stores/tree'
import { DEFAULT_AUTH_BASE, DEFAULT_CLIENT_ID, DEFAULT_SYNC_BASE, useCloudStore } from '../stores/cloud'

const props = defineProps<{ show: boolean }>()
const emit = defineEmits<{ (e: 'update:show', v: boolean): void }>()

const cloud = useCloudStore()
const tree = useTreeStore()
const prefs = usePrefsStore()
const message = uiMessage()

async function setSkipDiscardConfirm(v: boolean) {
  try {
    await prefs.setSkipDiscardConfirm(v)
  } catch (e) {
    message.error(String(e))
  }
}

const authBase = ref(DEFAULT_AUTH_BASE)
const clientId = ref(DEFAULT_CLIENT_ID)
const syncBase = ref(DEFAULT_SYNC_BASE)

/* ---------- 检查更新（tauri-plugin-updater：COS update.json + 签名校验） ---------- */
const appVersion = ref('')
const updateChecking = ref(false)
const updateBusy = ref(false)
const updateReady = ref(false)
const updateVersion = ref('')
const updateState = ref<'idle' | 'latest' | 'available' | 'downloading' | 'error'>('idle')
const updateStateText = computed(
  () =>
    ({
      idle: '',
      latest: '已是最新版本',
      available: '有可用更新',
      downloading: '下载安装中…',
      error: '检查失败',
    })[updateState.value] ?? '',
)
let pendingUpdate: Update | null = null

async function checkUpdate() {
  updateChecking.value = true
  updateState.value = 'idle'
  updateReady.value = false
  try {
    appVersion.value = await getVersion()
  } catch {
    appVersion.value = 'dev'
  }
  try {
    const u = await check().catch((e: unknown) => {
      throw new Error(describeUpdaterError(e))
    })
    if (u) {
      pendingUpdate = u
      updateVersion.value = u.version
      updateState.value = 'available'
      updateReady.value = true
    } else {
      updateState.value = 'latest'
    }
  } catch (e) {
    updateState.value = 'error'
    message.error(`检查更新失败：${String(e)}`)
  } finally {
    updateChecking.value = false
  }
}

async function installUpdate() {
  const u = pendingUpdate
  if (!u) return
  updateBusy.value = true
  updateState.value = 'downloading'
  try {
    await u.downloadAndInstall()
    message.success('安装完成，即将重启应用')
    await new Promise(r => setTimeout(r, 800))
    await relaunch()
  } catch (e) {
    // 安装失败不等于检查失败：保留「可升级」状态让用户能重试；提示要能照着做（安全软件/手动安装）
    message.error(`更新安装失败：${describeUpdaterError(e)}`, { duration: 12000 })
    updateState.value = 'available'
  } finally {
    updateBusy.value = false
  }
}

watch(
  () => props.show,
  s => {
    if (s) void getVersion().then(v => (appVersion.value = v)).catch(() => (appVersion.value = 'dev'))
  },
)
const username = ref('')
const password = ref('')
const busy = ref(false)
const advanced = ref(false)
const uploadAll = ref(true)
const uploadSelected = ref<string[]>([])
const uploading = ref(false)
const pullingAll = ref(false)
const cloudList = ref<{ id: string; name: string }[]>([])

const localOptions = computed(() => tree.collections.map(c => ({ label: c.name, value: c.id })))
const uploadTargets = computed(() =>
  uploadAll.value
    ? tree.collections.map(c => c.id)
    : uploadSelected.value,
)

const device = ref<{ userCode: string; link: string; deviceCode: string; interval: number } | null>(null)
const deviceOrigin = ref('')
let pollTimer: ReturnType<typeof setTimeout> | undefined

const loggedIn = computed(() => !!cloud.session)

watch(
  () => props.show,
  show => {
    if (show) {
      void cloud.loadSession()
      void refreshCloudList()
    } else {
      stopPoll()
    }
  },
)

function close() {
  emit('update:show', false)
  password.value = ''
}

/* ---------- 登录 ---------- */

async function doLogin() {
  if (!username.value.trim() || !password.value) {
    message.error('请输入账号与密码')
    return
  }
  busy.value = true
  try {
    await cloud.login(authBase.value, clientId.value, username.value.trim(), password.value)
    message.success(`已登录：${cloud.session?.username}`)
    password.value = ''
  } catch (e) {
    message.error(String(e))
  } finally {
    busy.value = false
  }
}

async function doLogout() {
  try {
    await cloud.logout()
    message.success('已登出')
  } catch (e) {
    message.error(String(e))
  }
}

/* ---------- 设备码登录 ---------- */

async function startDeviceLogin() {
  busy.value = true
  try {
    const v = await invoke<Record<string, unknown>>('cloud_device_start', {
      authBase: authBase.value,
      clientId: clientId.value,
    })
    device.value = {
      userCode: String(v.user_code ?? ''),
      link: String(v.verification_uri_complete ?? v.verification_uri ?? ''),
      deviceCode: String(v.device_code ?? ''),
      interval: Number(v.interval ?? 5),
    }
    try {
      deviceOrigin.value = new URL(device.value.link).origin
    } catch {
      deviceOrigin.value = ''
    }
    void openDeviceLink()
    schedulePoll(Number(v.interval ?? 5))
  } catch (e) {
    message.error(String(e))
  } finally {
    busy.value = false
  }
}

async function openDeviceLink() {
  if (device.value?.link) await openUrl(device.value.link)
}

function copyUserCode() {
  if (device.value) void window.navigator.clipboard.writeText(device.value.userCode)
}

function stopPoll() {
  if (pollTimer) clearTimeout(pollTimer)
  pollTimer = undefined
}

async function pollOnce() {
  if (!device.value) return
  try {
    const v = await invoke<Record<string, unknown>>('cloud_device_poll', {
      authBase: authBase.value,
      clientId: clientId.value,
      deviceCode: device.value.deviceCode,
    })
    const state = String(v.state)
    if (state === 'ok') {
      message.success(`已登录：${String(v.username)}`)
      await cloud.loadSession()
      stopPoll()
      device.value = null
      return
    }
    if (state === 'error') {
      message.error(String(v.message ?? '登录未完成'))
      stopPoll()
      device.value = null
      return
    }
    schedulePoll(device.value.interval)
  } catch (e) {
    message.error(String(e))
    stopPoll()
    device.value = null
  }
}

function schedulePoll(intervalSec: number) {
  if (pollTimer) clearTimeout(pollTimer)
  pollTimer = setTimeout(() => void pollOnce(), intervalSec * 1000)
}

function cancelDeviceLogin() {
  stopPoll()
  device.value = null
}

/* ---------- 集合同步 ---------- */

async function doUpload() {
  const ids = uploadTargets.value
  if (ids.length === 0) {
    message.error('没有可上传的集合')
    return
  }
  uploading.value = true
  try {
    let ok = 0
    let lastErr = ''
    for (const id of ids) {
      try {
        await cloud.pushCollection(id)
        ok++
      } catch (e) {
        lastErr = String(e)
      }
    }
    if (ok > 0) message.success(`已上传 ${ok}/${ids.length} 个集合${lastErr ? '（部分失败）' : ''}`)
    else message.error(lastErr || '上传失败')
    await refreshCloudList()
  } finally {
    uploading.value = false
  }
}

async function doPullAll() {
  pullingAll.value = true
  try {
    const list = await cloud.cloudCollections()
    let fresh = 0
    let skipped = 0
    for (const c of list) {
      const r = await cloud.pullCollection(c.id)
      if (r.conflict) skipped++
      else fresh++
    }
    await tree.load()
    message.success(`拉取完成：新增 ${fresh}，跳过已存在 ${skipped}`)
  } catch (e) {
    message.error(String(e))
  } finally {
    pullingAll.value = false
  }
}

async function doPull(id: string, name: string) {
  try {
    const r = await cloud.pullCollection(id)
    if (r.conflict) {
      confirmModal({
        title: '集合已存在',
        lead: '本地已有集合 ',
        name,
        message: '，用云端覆盖本地？此操作不可撤销。',
        actions: [
          { key: 'cancel', label: '取消', cancel: true },
          { key: 'overwrite', label: '用云端覆盖', kind: 'primary' },
        ],
        onSelect: async key => {
          if (key !== 'overwrite') return
          try {
            await cloud.pullCollection(id, true)
            await tree.load()
            message.success('已用云端覆盖本地')
          } catch (e) {
            message.error(String(e))
          }
        },
      })
    } else {
      await tree.load()
      message.success(`已拉取「${name}」`)
    }
  } catch (e) {
    message.error(String(e))
  }
}

async function refreshCloudList() {
  try {
    cloudList.value = await cloud.cloudCollections()
  } catch {
    cloudList.value = []
  }
}
</script>

<template>
  <n-modal
    :show="props.show"
    preset="card"
    title="设置"
    style="width: 520px"
    @update:show="
      (s: boolean) => {
        if (!s) close()
      }
    "
  >
    <div class="set-section">
      <div class="set-section-title">通用</div>

      <div class="set-field">
        <label>关闭标签页</label>
        <div class="set-sync">
          <n-switch
            :value="prefs.skipDiscardConfirm"
            size="small"
            @update:value="(v: boolean) => setSkipDiscardConfirm(v)"
          />
          <span class="set-muted">有未保存更改时不再询问，直接放弃</span>
        </div>
      </div>
    </div>
    <div class="set-section">
      <div class="set-section-title">云端</div>

      <div class="set-field">
        <label>高级设置</label>
        <n-checkbox v-model:checked="advanced" size="small">
          <span class="set-muted">勾选以修改服务地址（默认配置适用于绝大多数场景）</span>
        </n-checkbox>
      </div>
      <div class="set-field">
        <label>认证服务</label>
        <n-input v-model:value="authBase" size="small" :disabled="!advanced" :input-props="{ spellcheck: false }" />
      </div>
      <div class="set-field">
        <label>Client ID</label>
        <n-input v-model:value="clientId" size="small" :disabled="!advanced" :input-props="{ spellcheck: false }" />
      </div>
      <div class="set-field">
        <label>同步服务</label>
        <n-input v-model:value="syncBase" size="small" :disabled="!advanced" :input-props="{ spellcheck: false }" />
      </div>

      <div class="set-divider" />

      <template v-if="!loggedIn">
        <div class="set-actions" style="justify-content: flex-start">
          <n-button size="small" type="primary" :loading="busy" @click="startDeviceLogin">
            浏览器登录（微信 / 账密 / TOTP）
          </n-button>
        </div>
        <div v-if="device" class="set-device">
          <div>
            在浏览器打开 <b>{{ deviceOrigin }}</b
            >，输入用户码：
          </div>
          <div class="set-usercode">{{ device.userCode }}</div>
          <div class="set-actions">
            <n-button size="small" @click="copyUserCode">复制用户码</n-button>
            <n-button size="small" @click="openDeviceLink">打开登录页</n-button>
            <n-button size="small" quaternary @click="cancelDeviceLogin">取消</n-button>
          </div>
          <div class="set-muted">等待授权中，每 {{ device.interval }} 秒自动检测…</div>
        </div>
        <div class="set-divider" />
        <div class="set-field">
          <label>账号</label>
          <n-input v-model:value="username" size="small" placeholder="auth 账号" />
        </div>
        <div class="set-field">
          <label>密码</label>
          <n-input
            v-model:value="password"
            type="password"
            show-password-on="click"
            size="small"
            placeholder="密码（明文传输至认证服务，本机加密存储 token）"
            @keydown.enter="doLogin"
          />
        </div>
        <div class="set-actions">
          <n-button size="small" type="primary" :disabled="busy" @click="doLogin">账密登录</n-button>
        </div>
      </template>
      <template v-else>
        <div class="set-field">
          <label>当前用户</label>
          <n-tag size="small" type="success" :bordered="false">{{ cloud.session?.username }}</n-tag>
        </div>
        <div class="set-field">
          <label>上传到云端</label>
          <div class="set-sync">
            <n-button size="small" type="primary" :loading="uploading" @click="doUpload">
              上传全部集合（{{ tree.collections.length }}）
            </n-button>
            <n-checkbox v-model:checked="uploadAll" size="small" style="margin-left: 4px">
              <span style="font-size: 12px">全部</span>
            </n-checkbox>
          </div>
        </div>
        <div v-if="!uploadAll" class="set-field">
          <label>选择集合</label>
          <n-select
            v-model:value="uploadSelected"
            multiple
            size="small"
            :options="localOptions"
            placeholder="选择要上传的集合（可多选）"
          />
        </div>
        <div class="set-field">
          <label>从云端拉取</label>
          <div class="set-sync">
            <n-button size="small" :loading="pullingAll" @click="doPullAll">同步到本地</n-button>
            <span class="set-muted">或点下方云端名称单独拉取；已存在同 id 时自动跳过</span>
          </div>
        </div>
        <div class="set-field">
          <label>云端集合</label>
          <div class="cloud-list">
            <n-button
              v-for="c in cloudList"
              :key="c.id"
              size="tiny"
              quaternary
              @click="doPull(c.id, c.name)"
            >
              ↧ {{ c.name }}
            </n-button>
            <span v-if="cloudList.length === 0" class="set-muted">云端暂无集合，点「上传全部集合」先上传</span>
          </div>
        </div>
        <div class="set-actions">
          <n-button size="small" @click="doLogout">登出</n-button>
        </div>
      </template>
      <p class="set-note">
        凭证与 token 在本机以 AES-GCM 加密存储；集合同步数据按账号隔离。
      </p>
    </div>

    <div class="set-section">
      <div class="set-section-title">关于与更新</div>
      <div class="update-row">
        <span class="set-muted">当前版本 v{{ appVersion }}</span>
        <span class="update-state" :class="updateState">{{ updateStateText }}</span>
        <n-button size="tiny" :loading="updateChecking" :disabled="updateBusy" @click="checkUpdate">
          检查更新
        </n-button>
      </div>
      <p class="set-note">
        更新包经签名校验后安装（Windows/Linux 支持自动更新；macOS 未签名构建暂不支持，请到下载页取新包）。
        <button
          v-if="updateReady"
          class="update-restart"
          @click="installUpdate"
        >
          重启并升级到 v{{ updateVersion }}
        </button>
      </p>
    </div>
  </n-modal>
</template>

<style scoped>
.set-section-title {
  font-size: 12px;
  font-weight: 600;
  color: #303030;
  margin-bottom: 10px;
}

.set-field {
  display: grid;
  grid-template-columns: 100px 1fr;
  gap: 10px;
  align-items: center;
  margin-bottom: 10px;
}

.set-field label {
  font-size: 12px;
  color: #6b7280;
}

.set-sync {
  display: flex;
  align-items: center;
  gap: 8px;
}

.set-sync .n-select {
  flex: 1;
}

.set-divider {
  height: 0.5px;
  background: #f2f2f2;
  margin: 12px 0;
}

.set-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}

.set-muted {
  font-size: 12px;
  color: #9ca3af;
}

.set-device {
  border: 0.5px solid #f2f2f2;
  border-radius: 6px;
  padding: 10px 12px;
  font-size: 12px;
  margin-bottom: 10px;
}

.set-usercode {
  font-family: var(--pm-font-code);
  font-size: 18px;
  font-weight: 700;
  letter-spacing: 2px;
  color: #303030;
  margin: 8px 0;
}

.cloud-list {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.update-row {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 8px;
}

.update-state {
  font-size: 12px;
}

.update-state.latest {
  color: #3fb56e;
}

.update-state.available {
  color: #ff6c37;
  font-weight: 600;
}

.update-state.downloading {
  color: #d97706;
}

.update-state.error {
  color: #e14c3b;
}

.update-restart {
  border: none;
  background: none;
  color: #3a82e6;
  cursor: pointer;
  font-size: 12px;
  padding: 0;
  text-decoration: underline;
}

.set-note {
  font-size: 11px;
  color: #9ca3af;
  margin: 14px 0 0;
  line-height: 1.6;
}
</style>
