import { ApiFailure } from '~/api/client'

/** Слова для ошибки: по коду, иначе текст сервера */
export function useErrorText() {
  const { t, te } = useI18n()
  return (e: unknown): string => {
    const code = e instanceof ApiFailure ? e.code : typeof e === 'string' ? e : ''
    if (code && te(`err.${code}`)) return t(`err.${code}`)
    return e instanceof ApiFailure && e.message ? e.message : t('err.http')
  }
}
/** Действие по кнопке: занято, пока идёт; не вышло — скажет внизу */
export function useAct() {
  const busy = ref(false)
  const ui = useUi()
  const words = useErrorText()
  async function act<T>(fn: () => Promise<T>, done?: string): Promise<T | undefined> {
    if (busy.value) return
    busy.value = true
    try {
      const result = await fn()
      if (done) ui.say(done)
      return result
    }
    catch (e) { ui.say(words(e)) }
    finally { busy.value = false }
  }
  return { busy, act }
}
