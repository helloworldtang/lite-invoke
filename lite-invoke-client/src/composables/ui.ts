import type { DialogApi, MessageApi } from 'naive-ui'

let dialogApi: DialogApi | null = null
let messageApi: MessageApi | null = null

export function bindUiApis(dialog: DialogApi, message: MessageApi) {
  dialogApi = dialog
  messageApi = message
}

export function uiDialog(): DialogApi {
  if (!dialogApi) throw new Error('dialog api 未初始化')
  return dialogApi
}

export function uiMessage(): MessageApi {
  if (!messageApi) throw new Error('message api 未初始化')
  return messageApi
}

export function confirmDanger(opts: {
  title: string
  content: string
  positiveText?: string
  onPositiveClick: () => void | Promise<void>
}) {
  uiDialog().warning({
    title: opts.title,
    content: opts.content,
    positiveText: opts.positiveText ?? '删除',
    negativeText: '取消',
    onPositiveClick: opts.onPositiveClick,
  })
}
