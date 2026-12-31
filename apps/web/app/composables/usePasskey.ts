import { browserSupportsWebAuthn, startAuthentication, startRegistration } from '@simplewebauthn/browser'
import type { Challenge, Join } from '~/api/types'
import { ApiFailure, api } from '~/api/client'
import { deviceName } from '~/utils/device'

/** Окно ключа закрыли — это не ошибка, говорить нечего */
export class Dismissed extends Error {}
async function ask<T>(run: () => Promise<T>): Promise<T> {
  try { return await run() }
  catch (e) {
    if (['NotAllowedError', 'AbortError'].includes((e as Error).name)) throw new Dismissed()
    if ((e as Error).name === 'InvalidStateError') throw new ApiFailure(409, 'passkey_known', '')
    throw new ApiFailure(0, 'passkey_failed', '')
  }
}
type Create = Parameters<typeof startRegistration>[0]['optionsJSON']
type Get = Parameters<typeof startAuthentication>[0]['optionsJSON']

export function usePasskey() {
  const hub = useHub()
  const ready = computed(() => !!hub.boot?.passkeys && browserSupportsWebAuthn())
  async function create(path: string, body?: Join) {
    const c = await api.post<Challenge>(path, body)
    const credential = await ask(() => startRegistration({ optionsJSON: c.options as Create }))
    await api.post(`${path}/finish`, { challengeId: c.challengeId, label: deviceName(), credential })
  }
  return {
    ready,
    join: (who: Join) => create('/auth/passkey/register', who),
    add: () => create('/me/passkeys'),
    async login() {
      const c = await api.post<Challenge>('/auth/passkey/login')
      const credential = await ask(() => startAuthentication({ optionsJSON: c.options as Get }))
      await api.post('/auth/passkey/login/finish', { challengeId: c.challengeId, credential })
    },
  }
}
