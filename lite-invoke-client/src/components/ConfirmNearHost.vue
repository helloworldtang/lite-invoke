<script setup lang="ts">
import { NButton } from 'naive-ui'
import { onBeforeUnmount, onMounted, computed } from 'vue'
import { closeConfirmNear, confirmNearState } from '../composables/confirmNear'

const state = confirmNearState()

/* 卡片锚在触发点右下，越界翻转/收拢。
   坐标取整到设备像素：触控板的 clientX/Y 带小数，合成层落在半像素上会让 WebKit 重采样整层 → 文字发糊 */
const CARD_W = 240
const CARD_H = 132
const pos = computed(() => {
  if (!state.value) return { left: '0px', top: '0px' }
  const left = state.value.x + 12 + CARD_W > window.innerWidth ? Math.max(8, state.value.x - CARD_W - 12) : state.value.x + 12
  const top = state.value.y + 12 + CARD_H > window.innerHeight ? Math.max(8, state.value.y - CARD_H - 12) : state.value.y + 12
  return { left: `${Math.round(left)}px`, top: `${Math.round(top)}px` }
})

function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') closeConfirmNear()
}
onMounted(() => window.addEventListener('keydown', onKey))
onBeforeUnmount(() => window.removeEventListener('keydown', onKey))

async function onConfirm() {
  const c = state.value
  if (!c) return
  closeConfirmNear()
  await c.onConfirm()
}
</script>

<template>
  <Teleport to="body">
    <div v-if="state" class="confirm-near-mask" @click="closeConfirmNear()">
      <div class="confirm-near-card" :style="pos" @click.stop>
        <div class="confirm-near-title">{{ state.title }}</div>
        <div class="confirm-near-content">{{ state.content }}</div>
        <div class="confirm-near-actions">
          <NButton size="tiny" @click="closeConfirmNear()">取消</NButton>
          <NButton size="tiny" type="primary" @click="onConfirm">{{ state.confirmText }}</NButton>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.confirm-near-mask {
  position: fixed;
  inset: 0;
  z-index: 3000;
}

/* 遮罩内绝对定位（不单独 position:fixed）：fixed 元素在 WKWebView 里自成一个合成层、不参与像素对齐，
   坐标稍带小数整层文字都会被重采样发糊 */
.confirm-near-card {
  position: absolute;
  width: 240px;
  background: #fff;
  border: 0.5px solid #e5e7eb;
  border-radius: 8px;
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.14);
  padding: 10px 12px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.confirm-near-title {
  font-size: 12px;
  font-weight: 700;
  color: #303030;
}

.confirm-near-content {
  font-size: 12px;
  color: #6b7280;
  line-height: 1.5;
  word-break: break-all;
}

.confirm-near-actions {
  display: flex;
  justify-content: flex-end;
  gap: 6px;
  margin-top: 2px;
}
</style>
