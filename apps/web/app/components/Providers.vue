<script setup lang="ts">
import type { Provider } from '~/api/types'

/** Вход через то, что у человека уже есть. Обычные ссылки: дальше его ведёт сервер */
const props = defineProps<{ query?: Record<string, string | undefined>, known?: Provider[] }>()
const hub = useHub()
const { locale } = useI18n()
const NAMES: Record<Provider, [string, string]> = {
  google: ['Google', 'simple-icons:google'], apple: ['Apple', 'simple-icons:apple'], discord: ['Discord', 'simple-icons:discord'],
  telegram: ['Telegram', 'simple-icons:telegram'], twitch: ['Twitch', 'simple-icons:twitch'],
}
const list = computed(() => (hub.boot?.providers ?? []).filter(p => !props.known?.includes(p)).map(id => ({ id, name: NAMES[id][0], icon: NAMES[id][1] })))
function href(id: Provider) {
  const q = new URLSearchParams({ lang: locale.value })
  for (const [k, v] of Object.entries(props.query ?? {})) if (v) q.set(k, v)
  return `/api/auth/providers/${id}/start?${q}`
}
</script>
<template>
  <div v-if="list.length" class="prov"><a v-for="p in list" :key="p.id" class="round" :href="href(p.id)" :aria-label="$t('login.with', { name: p.name })" :title="p.name"><Icon :name="p.icon" class="ic" aria-hidden="true" /></a></div>
</template>
