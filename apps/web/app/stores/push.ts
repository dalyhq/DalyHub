import type { PushState } from '~/api/types'
import { api } from '~/api/client'

const bytes = (key: string) => Uint8Array.from(atob(key.replace(/-/g, '+').replace(/_/g, '/')), c => c.charCodeAt(0))

/** Уведомления в этом браузере, когда сайт закрыт */
export const usePush = defineStore('push', () => {
  /** Почему включить нельзя: на iPhone уведомления есть только у сайта с экрана «Домой» */
  const barrier = computed(() => {
    if (!window.isSecureContext) return 'https'
    if ('PushManager' in window && 'serviceWorker' in navigator) return Notification.permission === 'denied' ? 'denied' : null
    return /iPhone|iPad/.test(navigator.userAgent) || (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1) ? 'ios' : 'old'
  })
  /** false — человек не разрешил */
  async function enable(state: PushState): Promise<boolean> {
    // Первым делом: Safari показывает вопрос только сразу после нажатия
    if (await Notification.requestPermission() !== 'granted' || !state.vapidKey) return false
    await navigator.serviceWorker.register('/sw.js')
    const manager = (await navigator.serviceWorker.ready).pushManager
    await (await manager.getSubscription())?.unsubscribe()
    const s = await manager.subscribe({ userVisibleOnly: true, applicationServerKey: bytes(state.vapidKey) })
    const { endpoint, keys } = s.toJSON()
    await api.put('/push/web', { endpoint, keys })
    return true
  }
  async function forget() {
    if (!('serviceWorker' in navigator)) return
    try { await (await (await navigator.serviceWorker.getRegistration('/'))?.pushManager.getSubscription())?.unsubscribe() }
    catch { /* браузер уже забыл её сам */ }
  }
  return { barrier, enable, forget }
})
