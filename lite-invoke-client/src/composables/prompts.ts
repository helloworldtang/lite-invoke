import { reactive } from 'vue'

interface NamePromptState {
  show: boolean
  title: string
  initial: string
  okText: string
  resolve: ((v: string | null) => void) | null
}

export const namePromptState = reactive<NamePromptState>({
  show: false,
  title: '',
  initial: '',
  okText: '确定',
  resolve: null,
})

export function promptName(opts: {
  title: string
  initial?: string
  okText?: string
}): Promise<string | null> {
  return new Promise(resolve => {
    namePromptState.title = opts.title
    namePromptState.initial = opts.initial ?? ''
    namePromptState.okText = opts.okText ?? '确定'
    namePromptState.resolve = resolve
    namePromptState.show = true
  })
}

export function finishNamePrompt(value: string | null) {
  namePromptState.show = false
  namePromptState.resolve?.(value)
  namePromptState.resolve = null
}

interface MovePromptState {
  show: boolean
  requestId: string
  collectionId: string
  resolve: ((v: string | null) => void) | null
}

export const movePromptState = reactive<MovePromptState>({
  show: false,
  requestId: '',
  collectionId: '',
  resolve: null,
})

/** 返回 '' 表示集合根目录，null 表示取消 */
export function promptMove(requestId: string, collectionId: string): Promise<string | null> {
  return new Promise(resolve => {
    movePromptState.requestId = requestId
    movePromptState.collectionId = collectionId
    movePromptState.resolve = resolve
    movePromptState.show = true
  })
}

export function finishMovePrompt(value: string | null) {
  movePromptState.show = false
  movePromptState.resolve?.(value)
  movePromptState.resolve = null
}
