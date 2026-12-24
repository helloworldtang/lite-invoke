import { ref } from 'vue'

/** 近锚删除确认（锚在触发点旁，零鼠标移动）；宿主 ConfirmNearHost 渲染 */
export interface NearConfirmState {
  title: string
  content: string
  /** 触发点视口坐标（右键菜单位置或按钮点击位置） */
  x: number
  y: number
  confirmText: string
  onConfirm: () => void | Promise<void>
}

const state = ref<NearConfirmState | null>(null)

export function confirmNear(opts: {
  title: string
  content: string
  /** 触发事件（取点击坐标）；右键菜单场景传菜单打开坐标 */
  event?: MouseEvent
  at?: { x: number; y: number }
  confirmText?: string
  onConfirm: () => void | Promise<void>
}): void {
  const pos = opts.at ?? (opts.event ? { x: opts.event.clientX, y: opts.event.clientY } : null)
  if (!pos) return
  state.value = {
    title: opts.title,
    content: opts.content,
    x: pos.x,
    y: pos.y,
    confirmText: opts.confirmText ?? '删除',
    onConfirm: opts.onConfirm,
  }
}

export function closeConfirmNear(): void {
  state.value = null
}

export function confirmNearState() {
  return state
}
