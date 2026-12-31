import type { What } from '~/api/types'
import { ApiFailure, api } from '~/api/client'

interface Kept { data: ShallowRef<unknown>, error: ShallowRef<ApiFailure | null>, busy: Promise<void> | null }
const kept = new Map<string, Kept>()

/** Данные с сервера: прошлый ответ показывается сразу, свежий — когда придёт. Перечитываются по событиям `on` */
export function useData<T>(path: string, on: What[] = []) {
  let k = kept.get(path)
  if (!k) kept.set(path, k = { data: shallowRef(null), error: shallowRef(null), busy: null })
  const own = k
  function reload(): Promise<void> {
    return own.busy ??= api.get<T>(path)
      .then((v) => { own.data.value = v; own.error.value = null }, (e) => { own.error.value = e instanceof ApiFailure ? e : new ApiFailure(0, 'http', '') })
      .finally(() => { own.busy = null })
  }
  // Событие пришло посреди чтения: ответ мог уйти раньше перемены
  const again = async () => { await own.busy; await reload() }
  const off = useLive().bus.on((what) => { if (what === 'all' || on.includes(what)) void again() })
  onScopeDispose(off)
  void reload()
  return { data: own.data as ShallowRef<T | null>, error: own.error, reload: again }
}
