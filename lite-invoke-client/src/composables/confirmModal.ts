import { ref } from 'vue'

/**
 * Postman 式确认弹窗（Save changes? 同款）：标题 + 加粗主体正文 + 可选「不再询问」+ 动作按钮
 * （左侧单独一组如「不保存」，右侧「取消 / 主操作」）。宿主 ConfirmModalHost 渲染。
 */
export interface ConfirmModalAction {
  key: string
  label: string
  kind?: 'secondary' | 'primary'
  /** 左侧单独一组（Postman：Don't save 在左，Cancel / Save changes 在右） */
  side?: 'left' | 'right'
  /** Esc / × / 点遮罩 等价于该动作 */
  cancel?: boolean
}

export interface ConfirmModalOptions {
  title: string
  /** 正文三段拼接：lead + 加粗 name + message（空格由调用方写在字符串里） */
  lead?: string
  name?: string
  message: string
  /** 勾选后不再询问（Postman：Always discard unsaved changes…）；不传则不显示 */
  dontAskLabel?: string
  dontAskHint?: string
  actions: ConfirmModalAction[]
  onSelect: (key: string, dontAsk: boolean) => void | Promise<void>
}

export type ConfirmModalState = ConfirmModalOptions & { dontAsk: boolean }

const state = ref<ConfirmModalState | null>(null)

export function confirmModal(opts: ConfirmModalOptions): void {
  state.value = { ...opts, dontAsk: false }
}

export function confirmModalState() {
  return state
}

/** 关闭并派发所选动作（先清状态再回调：回调里再开弹窗不会被旧状态覆盖） */
export function resolveConfirmModal(key: string): void {
  const s = state.value
  if (!s) return
  state.value = null
  void s.onSelect(key, s.dontAsk)
}
