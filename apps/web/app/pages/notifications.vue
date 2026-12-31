<script setup lang="ts">
import type { Notice, Notices } from '~/api/types'
import { api } from '~/api/client'
import { nb } from '~/utils/text'

const { t } = useI18n()
const hub = useHub()
const opener = useOpener()
const { act, busy } = useAct()
const { ago } = useFmt()
useHead({ title: () => t('notes.title') })
const { data, error, reload } = useData<Notices>('/notifications', ['notifications'])
const older = shallowRef<Notice[]>([])
const cursor = ref<string | null>()
watch(data, (d) => { if (!older.value.length) cursor.value = d?.nextCursor }, { immediate: true })
const items = computed(() => { const first = data.value?.items ?? []; return [...first, ...older.value.filter(x => !first.some(y => y.id === x.id))] })
const more = () => act(async () => { const r = await api.get<Notices>(`/notifications?cursor=${encodeURIComponent(cursor.value!)}`); older.value = [...older.value, ...r.items]; cursor.value = r.nextCursor })
const read = (ids?: string[]) => api.post('/notifications/read', ids ? { ids } : {}).then(() => { older.value = older.value.map(x => (!ids || ids.includes(x.id) ? { ...x, read: true } : x)); return Promise.all([reload(), hub.load()]) })
function open(n: Notice) {
  if (!n.read) void read([n.id])
  if (!n.webUrl) return
  if (n.serviceId) opener.open({ serviceId: n.serviceId, appUrl: n.appUrl, webUrl: n.webUrl })
  else void navigateTo(n.webUrl.startsWith('/') ? n.webUrl : new URL(n.webUrl).pathname + new URL(n.webUrl).search)
}
const ICON: Record<string, string> = { friends: 'ph:users', services: 'ph:stack' }
</script>
<template>
  <main class="page page--narrow"><div class="admin__head"><h1>{{ $t('notes.title') }}</h1><button v-if="data?.unread" class="btn btn--s" :disabled="busy" @click="act(() => read())">{{ $t('notes.readAll') }}</button></div>
    <Trouble v-if="error && !data" :of="error" @again="reload" />
    <div v-else-if="data && !items.length" class="blank"><p>{{ $t('notes.empty') }}</p></div>
    <div v-else-if="items.length" class="group notes">
      <button v-for="n in items" :key="n.id" class="line line--big" :data-new="!n.read" @click="open(n)">
        <img v-if="n.imageUrl" class="notes__art" :src="n.imageUrl" alt="" loading="lazy"><AppIcon v-else-if="n.service" :kind="n.service" :size="52" /><span v-else class="ghosticon"><Ic :n="ICON[n.topic] ?? 'ph:bell'" /></span>
        <span class="line__t"><b>{{ nb(n.title) }}</b><span>{{ nb(n.text) }}</span></span><small class="tn">{{ ago(n.createdAt) }}</small></button>
    </div>
    <button v-if="cursor" class="btn btn--wide" :disabled="busy" @click="more">{{ $t('notes.more') }}</button>
    <p class="foot"><NuxtLink class="link" to="/profile/notifications">{{ $t('notes.settings') }}</NuxtLink></p>
  </main>
</template>
