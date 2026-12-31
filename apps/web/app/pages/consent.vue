<script setup lang="ts">
import { api } from '~/api/client'
import { host } from '~/utils/text'

definePageMeta({ layout: 'bare' })
const { t, te } = useI18n()
const hub = useHub()
const { act, busy } = useAct()
useHead({ title: () => t('consent.title') })
const path = `/oauth/requests/${encodeURIComponent(String(useRoute().query.request ?? ''))}`
const ask = shallowRef<{ app: string, kind: string, homepage: string | null, scopes: string[] } | null>(null)
const gone = ref(false)
api.get<NonNullable<typeof ask.value>>(path).then((r) => { ask.value = r }, () => { gone.value = true })
const scopes = computed(() => (ask.value?.scopes ?? []).filter(s => te(`scope.${s}`)))
async function answer(approve: boolean) {
  const to = await act(() => api.post<{ redirect: string }>(path, { approve }))
  if (to) location.href = to.redirect
}
</script>
<template>
  <Entrance>
    <template v-if="gone"><h1>{{ $t('fail.expired.title') }}</h1><p>{{ $t('fail.expired.text') }}</p><NuxtLink class="btn btn--wide" to="/">{{ $t('c.home') }}</NuxtLink></template>
    <template v-else-if="ask"><div class="faces faces--two"><Face :of="hub.me!" :size="64" /><AppIcon :kind="ask.kind" :size="64" /></div>
      <h1>{{ $t('consent.to', { app: ask.app }) }}</h1><p>{{ ask.homepage ? $t('consent.leadAt', { host: host(ask.homepage) }) : $t('consent.lead') }}</p>
      <ul class="ticks ticks--left"><li v-for="s in scopes" :key="s"><Ic n="ph:check" /><b>{{ $t(`scope.${s}`) }}</b></li></ul>
      <button class="btn btn--main btn--wide" :disabled="busy" @click="answer(true)">{{ $t('consent.yes') }}</button>
      <button class="btn btn--wide" :disabled="busy" @click="answer(false)">{{ $t('c.cancel') }}</button></template>
  </Entrance>
</template>
