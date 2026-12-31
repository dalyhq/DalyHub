import type { Home } from '~/api/types'
import { type Brand, brandOf } from '~/utils/kinds'

/** Гостиная и выбор сервиса над ней: шапка и страница смотрят на одно и то же */
export const useRoom = defineStore('room', () => {
  const { data: home, error, reload } = useData<Home>('/home', ['home', 'friends', 'services', 'me'])
  const only = ref<Brand | 'all'>('all')
  const has = (b: Brand) => !!home.value?.services.some(s => brandOf(s.kind) === b)
  // DalyPhotos ещё не вышел, но место для него видно сразу
  const brands = computed(() => (['cinema', 'wave', 'photos'] as const).filter(b => b === 'photos' || has(b)))
  const brand = (serviceId: string): Brand => brandOf(home.value?.services.find(s => s.id === serviceId)?.kind)
  const mine = (serviceId?: string | null) => only.value === 'all' || (!!serviceId && brand(serviceId) === only.value)
  watch(brands, (list) => { if (only.value !== 'all' && !list.includes(only.value as 'photos')) only.value = 'all' })
  return { home, error, reload, only, has, brands, brand, mine }
})
