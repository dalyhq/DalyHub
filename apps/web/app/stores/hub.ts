import type { Bootstrap, Me } from '~/api/types'
import { api } from '~/api/client'

/** Кто вошёл и что это за дом */
export const useHub = defineStore('hub', () => {
  const boot = ref<Bootstrap | null>(null)
  /** Хаб не отвечает: показываем это, а не вход */
  const offline = ref(false)
  const me = computed(() => boot.value?.me ?? null)
  const name = computed(() => boot.value?.home || 'DalyHub')
  const { locale, setLocale } = useNuxtApp().$i18n

  async function load() {
    try {
      boot.value = await api.get<Bootstrap>('/bootstrap')
      offline.value = false
      if (me.value && me.value.lang !== locale.value) await setLocale(me.value.lang as typeof locale.value).catch(() => {})
    }
    catch { offline.value = true }
  }
  function set(next: Me) { if (boot.value) boot.value = { ...boot.value, me: next } }
  /** «Глазами участника»: до перезагрузки страницы */
  const asMember = ref(false)
  const isAdmin = computed(() => me.value?.role === 'admin' && !asMember.value)
  const now = useNow({ scheduler: tick => useIntervalFn(tick, 30_000) })
  const hidden = computed(() => !!me.value?.privateUntil && new Date(me.value.privateUntil) > now.value)

  async function edit(patch: Partial<Pick<Me, 'name' | 'handle' | 'email' | 'lang' | 'notifyOff' | 'quietHours'>>) { set(await api.patch<Me>('/me', patch)) }
  async function hide(on: boolean, hours?: number) { set(await api.put<Me>('/me/private', { on, ...(hours && { hours }) })) }
  async function logout() {
    await usePush().forget()
    await api.post('/auth/logout').catch(() => {})
    location.href = '/login'
  }
  return { boot, me, name, offline, load, set, asMember, isAdmin, hidden, edit, hide, logout }
})
