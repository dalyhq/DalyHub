<script setup lang="ts">
import type { Services } from '~/api/types'

const route = useRoute()
const { t } = useI18n()
useHead({ title: () => t('adm.tabs.services') })
const { data, error, reload } = useData<Services>('/admin/services', ['services'])
const open = ref<string | null>(null)
// Раскрыт тот, с которым что-то происходит, иначе первый
watch(data, (d, was) => { if (d && !was) open.value = (d.items.find(s => s.pendingUrl || (s.task && !s.task.done)) ?? d.items[0])?.id ?? null }, { immediate: true })
// Загрузка и время работы меняются без событий
useIntervalFn(() => { if (!document.hidden) void reload() }, 15_000)
const connect = ref<{ tab: 'code' | 'docker' | 'site', kind?: string, serviceId?: string } | null>(null)
const slot = computed(() => !data.value?.items.some(s => s.kind === 'dalyphotos'))
onMounted(() => {
  const how = route.query.connect
  if (typeof how !== 'string') return
  connect.value = how === 'dalyphotos' ? { tab: 'docker', kind: how } : { tab: 'code' }
  void navigateTo(route.path, { replace: true })
})
</script>
<template>
  <section class="admin__main">
    <div class="admin__head"><h1>{{ $t('adm.tabs.services') }}</h1><button class="btn" @click="connect = { tab: 'code' }"><Ic n="ph:plus" /><span>{{ $t('svc.connect') }}</span></button></div>
    <Trouble v-if="error && !data" :of="error" @again="reload" />
    <template v-else-if="data">
      <ServiceCard v-for="s in data.items" :key="s.id" :of="s" :open="open === s.id" @toggle="open = open === s.id ? null : s.id" @changed="reload" @code="connect = { tab: 'code', serviceId: s.id }" />
      <article v-if="slot" class="group svc"><div class="line line--big"><AppIcon kind="dalyphotos" :size="52" /><span class="line__t"><b>DalyPhotos</b><span>{{ data.photosSlot ? $t('svc.slotReady', { folder: data.photosSlot.mediaDir }) : $t('home.soon') }}</span></span><button class="btn btn--s" @click="connect = { tab: 'docker', kind: 'dalyphotos' }">{{ $t(data.photosSlot ? 'c.change' : 'svc.slot') }}</button></div></article>
      <ConnectDialog v-if="connect" v-bind="connect" :slot-photos="data.photosSlot" @close="connect = null; reload()" />
    </template>
  </section>
</template>
