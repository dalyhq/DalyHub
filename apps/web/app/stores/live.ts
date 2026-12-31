import type { What } from '~/api/types'

/** Сервер говорит, что устарело; страницы перечитывают нужное */
export const useLive = defineStore('live', () => {
  const bus = useEventBus<What>('live')
  let source: EventSource | null = null
  let lost = false
  function connect() {
    if (source) return
    source = new EventSource('/api/live')
    for (const what of ['home', 'friends', 'notifications', 'me', 'agent', 'services', 'people', 'all'] as What[]) source.addEventListener(what, () => bus.emit(what))
    // Связь пропадала: что изменилось за это время, неизвестно
    source.onopen = () => { if (lost) bus.emit('all'); lost = false }
    source.onerror = () => {
      lost = true
      // Браузер переподключается сам, но не после ответа с ошибкой
      if (source?.readyState === EventSource.CLOSED) { source = null; setTimeout(connect, 15_000) }
    }
  }
  return { connect, bus }
})
