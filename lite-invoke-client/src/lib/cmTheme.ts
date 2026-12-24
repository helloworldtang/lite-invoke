import { HighlightStyle } from '@codemirror/language'
import { tags } from '@lezer/highlight'

/** Postman 配色的响应高亮：键红 / 串蓝 / 数字深灰 / 布尔蓝 / null 红 */
export const pmHighlight = HighlightStyle.define([
  { tag: tags.propertyName, color: '#d03050' },
  { tag: tags.string, color: '#2f67cc' },
  { tag: tags.number, color: '#303030' },
  { tag: tags.bool, color: '#3a82e6', fontWeight: '600' },
  { tag: tags.null, color: '#e14c3b' },
  { tag: tags.keyword, color: '#3a82e6', fontWeight: '600' },
  { tag: [tags.tagName, tags.angleBracket], color: '#303030' },
  { tag: tags.attributeName, color: '#d03050' },
  { tag: tags.attributeValue, color: '#2f67cc' },
])
