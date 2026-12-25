import { ref } from 'vue'

/**
 * Postman 式元信息弹层开关：悬停短暂停留即出、移出即收；点击钉住 / 取消（钉住期间移出不收）；
 * 点击外部收起。触发器与弹层内容都挂 enter / leave，二者之间移动不会闪。
 */
export function useHoverPin(delayMs = 120) {
  const show = ref(false)
  const pinned = ref(false)
  let timer: ReturnType<typeof setTimeout> | undefined

  function arm(on: boolean) {
    clearTimeout(timer)
    timer = setTimeout(() => (show.value = on), delayMs)
  }

  /** 悬停：已钉住则保持；否则延时打开 */
  function enter() {
    if (pinned.value) return
    arm(true)
  }

  /** 移出：已钉住则保持；否则延时关闭 */
  function leave() {
    if (pinned.value) return
    arm(false)
  }

  /** 点击：切换钉住态并立即生效 */
  function click() {
    clearTimeout(timer)
    pinned.value = !pinned.value
    show.value = pinned.value
  }

  function close() {
    clearTimeout(timer)
    pinned.value = false
    show.value = false
  }

  return { show, pinned, enter, leave, click, clickoutside: close, close }
}
