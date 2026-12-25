<script setup lang="ts">
import { CloseOutline, InformationCircle } from '@vicons/ionicons5'
import { NCheckbox, NIcon, NTooltip } from 'naive-ui'
import { computed, onBeforeUnmount, onMounted } from 'vue'
import { confirmModalState, resolveConfirmModal } from '../composables/confirmModal'

/* Postman 式确认弹窗宿主：标题 14px 粗、正文 13px 深色（加粗名字）、26px 按钮；入场只动透明度，不动 transform（不留合成层） */
const state = confirmModalState()

const leftActions = computed(() => state.value?.actions.filter(a => a.side === 'left') ?? [])
const rightActions = computed(() => state.value?.actions.filter(a => a.side !== 'left') ?? [])
const cancelKey = computed(() => state.value?.actions.find(a => a.cancel)?.key ?? null)

function cancel() {
  if (cancelKey.value) resolveConfirmModal(cancelKey.value)
}

function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') cancel()
}
onMounted(() => window.addEventListener('keydown', onKey))
onBeforeUnmount(() => window.removeEventListener('keydown', onKey))
</script>

<template>
  <Teleport to="body">
    <div v-if="state" class="cfm-mask" @click="cancel">
      <div class="cfm-card" role="dialog" aria-modal="true" @click.stop>
        <div class="cfm-head">
          <span class="cfm-title">{{ state.title }}</span>
          <button class="cfm-close" title="关闭" @click="cancel">
            <n-icon :size="16"><CloseOutline /></n-icon>
          </button>
        </div>
        <div class="cfm-body">
          <span v-if="state.lead">{{ state.lead }}</span><b v-if="state.name" class="cfm-name">{{ state.name }}</b><span>{{ state.message }}</span>
        </div>
        <div v-if="state.dontAskLabel" class="cfm-dontask">
          <n-checkbox v-model:checked="state.dontAsk" size="small">{{ state.dontAskLabel }}</n-checkbox>
          <n-tooltip v-if="state.dontAskHint" placement="top">
            <template #trigger>
              <n-icon :size="14" class="cfm-hint"><InformationCircle /></n-icon>
            </template>
            {{ state.dontAskHint }}
          </n-tooltip>
        </div>
        <div class="cfm-actions">
          <button
            v-for="a in leftActions"
            :key="a.key"
            class="cfm-btn"
            :class="a.kind"
            @click="resolveConfirmModal(a.key)"
          >
            {{ a.label }}
          </button>
          <span class="cfm-spacer" />
          <button
            v-for="a in rightActions"
            :key="a.key"
            class="cfm-btn"
            :class="a.kind"
            @click="resolveConfirmModal(a.key)"
          >
            {{ a.label }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.cfm-mask {
  position: fixed;
  inset: 0;
  z-index: 3000;
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(0, 0, 0, 0.4);
  animation: cfm-fade 0.18s ease-out;
}

.cfm-card {
  width: 440px;
  max-width: calc(100vw - 48px);
  background: #ffffff;
  border-radius: var(--pm-radius-l);
  box-shadow: var(--pm-shadow-pop);
  padding: 16px 20px 20px;
  color: var(--pm-grey-90);
  animation: cfm-card-in 0.18s ease-out;
}

@keyframes cfm-fade {
  from {
    opacity: 0;
  }
}

@keyframes cfm-card-in {
  from {
    opacity: 0;
  }
}

.cfm-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.cfm-title {
  font-size: 14px;
  font-weight: 700;
  line-height: 1.3;
  color: var(--pm-grey-90);
}

.cfm-close {
  display: flex;
  border: none;
  background: transparent;
  color: var(--pm-grey-50);
  cursor: pointer;
  padding: 4px;
  border-radius: var(--pm-radius-s);
}

.cfm-close:hover {
  background: var(--pm-grey-10);
}

.cfm-body {
  margin-top: 10px;
  font-size: 13px;
  line-height: 1.6;
  color: var(--pm-grey-90);
  word-break: break-word;
}

.cfm-name {
  font-weight: 700;
}

.cfm-dontask {
  margin-top: 12px;
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 13px;
}

.cfm-dontask :deep(.n-checkbox__label) {
  font-size: 13px;
}

.cfm-hint {
  color: var(--pm-grey-40);
}

.cfm-actions {
  margin-top: 16px;
  display: flex;
  align-items: center;
  gap: 8px;
}

.cfm-spacer {
  flex: 1;
}

.cfm-btn {
  height: 26px;
  padding: 0 14px;
  border-radius: var(--pm-radius-s);
  border: 1px solid #dcdfe4;
  background: #ffffff;
  color: var(--pm-grey-90);
  font-size: 13px;
  font-weight: 500;
  font-family: inherit;
  cursor: pointer;
}

.cfm-btn:hover {
  background: var(--pm-grey-05);
}

.cfm-btn.primary {
  background: var(--pm-orange-50);
  border-color: var(--pm-orange-50);
  color: #ffffff;
  font-weight: 600;
}

.cfm-btn.primary:hover {
  background: var(--pm-orange-60);
}
</style>
