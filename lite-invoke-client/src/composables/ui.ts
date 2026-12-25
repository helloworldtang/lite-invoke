import type { MessageApi } from 'naive-ui'

let messageApi: MessageApi | null = null

export function bindUiApis(message: MessageApi) {
  messageApi = message
}

export function uiMessage(): MessageApi {
  if (!messageApi) throw new Error('message api 未初始化')
  return messageApi
}
