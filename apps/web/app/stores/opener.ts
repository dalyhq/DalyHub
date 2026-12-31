import type { Apps } from '~/api/types'
import { platform } from '~/utils/device'

export interface Openable { serviceId: string, appUrl?: string | null, webUrl: string }
export type How = 'app' | 'site'

/** Хаб сам ничего не играет: открывает приложение или сайт. Что выбрать, спрашивает один раз на сервис и устройство */
export const useOpener = defineStore('opener', () => {
  const choice = useLocalStorage<Record<string, How>>('dh_open', {})
  const asking = shallowRef<Openable | null>(null)
  const apps = useData<Apps>('/apps', ['services']).data
  const { t } = useNuxtApp().$i18n
  const ui = useUi()
  const service = (id: string) => apps.value?.services.find(s => s.serviceId === id)
  /** Приложения для этого устройства не бывает — и спрашивать не о чем */
  const hasApp = (id: string) => { const s = service(id); return !s || s.builds.some(b => b.platform === platform()) }

  function site(url: string) { window.open(url, '_blank', 'noopener') }
  function app(x: Openable) {
    let left = false
    const away = () => { left = true }
    window.addEventListener('blur', away, { once: true })
    document.addEventListener('visibilitychange', away, { once: true })
    location.href = x.appUrl!
    // Узнать, стоит ли приложение, браузер не даёт. Страница осталась впереди — скорее всего, его нет
    setTimeout(() => {
      window.removeEventListener('blur', away)
      document.removeEventListener('visibilitychange', away)
      if (!left) ui.say(t('open.silent', { app: service(x.serviceId)?.title ?? 'Daly' }), { action: t('open.site'), run: () => { choice.value = { ...choice.value, [x.serviceId]: 'site' }; site(x.webUrl) } })
    }, 2200)
  }
  function open(x: Openable) {
    const how = choice.value[x.serviceId]
    if (!x.appUrl || how === 'site' || !hasApp(x.serviceId)) return site(x.webUrl)
    if (how === 'app') return app(x)
    asking.value = x
  }
  function choose(how: How) {
    const x = asking.value
    if (!x) return
    choice.value = { ...choice.value, [x.serviceId]: how }
    asking.value = null
    if (how === 'app') app(x)
    else site(x.webUrl)
  }
  return { choice, asking, apps, service, hasApp, open, choose, site }
})
