import { describe, expect, it } from 'vitest'
import { readFileSync } from 'node:fs'
import { resolveInjection, type CredRequest, type FolderNode } from '../src/cred.js'

/** 契约源：contracts/credential-injection.json —— 与客户端 resolve_for_request 共用同一份场景与期望值 */
const contract = JSON.parse(
  readFileSync(new URL('../../contracts/credential-injection.json', import.meta.url), 'utf8'),
) as ContractFile

interface ContractFile {
  scenarios: {
    name: string
    folders: FolderNode[]
    requests: ContractRequest[]
    capturedTokens: Record<string, string>
    cases: { requestId: string; why?: string; expected: { headerName: string; headerValue: string } | null }[]
  }[]
}

interface ContractRequest {
  id: string
  folderId: string | null
  credentialConfig?: object
  credentialSourceId?: string
}

describe('契约：credential-injection.json（resolveInjection 对齐客户端）', () => {
  for (const sc of contract.scenarios) {
    describe(`场景 ${sc.name}`, () => {
      const requests: CredRequest[] = sc.requests.map(r => ({
        id: r.id,
        folderId: r.folderId,
        name: r.id,
        type: 'http',
        config: '{}',
        credentialConfig: r.credentialConfig ? JSON.stringify(r.credentialConfig) : null,
        credentialSourceId: r.credentialSourceId ?? null,
      }))
      const captured = new Map(Object.entries(sc.capturedTokens))

      for (const c of sc.cases) {
        it(c.why ?? c.requestId, () => {
          const inj = resolveInjection(requests, c.requestId, captured, sc.folders)
          if (c.expected === null) {
            expect(inj).toBeNull()
          } else {
            expect(inj).toEqual(c.expected)
          }
        })
      }
    })
  }
})
