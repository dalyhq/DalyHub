<script setup lang="ts">
import type { Found, Hit } from '~/api/types'
import { api } from '~/api/client'
import { nb } from '~/utils/text'

/** Администратор сам решает, какая музыка — саундтрек этого тайтла */
const props = defineProps<{ serviceId: string, titleId: string, title: string }>()
const emit = defineEmits<{ close: [], done: [] }>()
const open = computed({ get: () => true, set: () => emit('close') })
const { t } = useI18n()
const { act, busy } = useAct()
const q = ref(props.title)
const albums = shallowRef<(Hit & { serviceId: string })[] | null>(null)
const search = useDebounceFn(async (text: string) => {
  try {
    const found = await api.get<Found>(`/search?q=${encodeURIComponent(text)}`)
    albums.value = found.services.filter(s => s.kind === 'dalywave').flatMap(s => s.items.filter(x => x.kind === 'album' || x.kind === 'playlist').map(x => ({ ...x, serviceId: s.serviceId })))
  }
  catch { albums.value = [] }
}, 200)
watch(q, (text) => { if (text.trim()) void search(text.trim()) }, { immediate: true })
const path = `/admin/ost/${props.serviceId}/${encodeURIComponent(props.titleId)}`
async function save(run: () => Promise<unknown>, said: string) {
  if (await act(async () => { await run(); return true }, said)) { emit('done'); emit('close') }
}
const pin = (x: Hit & { serviceId: string }) => save(() => api.put(path, { title: props.title, soundtrack: { serviceId: x.serviceId, id: x.id, title: x.title } }), t('ost.pinned', { name: x.title }))
</script>
<template>
  <Modal v-model="open" :title="$t('ost.pick', { title: nb(title) })">
    <input v-model="q" class="field" :aria-label="$t('ost.search')" :placeholder="$t('ost.search')">
    <div class="picks">
      <button v-for="x in albums" :key="x.id" class="hit" :disabled="busy" @click="pin(x)"><img v-if="x.coverUrl" class="sq" :src="x.coverUrl" alt=""><span class="line__t"><b class="cut">{{ nb(x.title) }}</b><span class="cut">{{ x.subtitle }}</span></span></button>
      <p v-if="albums && !albums.length" class="empty">{{ $t('ost.empty') }}</p>
    </div>
    <div class="btns"><button class="btn btn--s" :disabled="busy" @click="save(() => api.del(path), $t('ost.autoOn'))">{{ $t('ost.auto') }}</button>
      <button class="btn btn--s" :disabled="busy" @click="save(() => api.put(path, { title, soundtrack: null }), $t('ost.noneOn'))">{{ $t('ost.none') }}</button></div>
  </Modal>
</template>
