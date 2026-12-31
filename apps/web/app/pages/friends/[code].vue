<script setup lang="ts">
import { api } from '~/api/client'
import { firstName } from '~/utils/text'

definePageMeta({ layout: 'bare' })
const route = useRoute()
const hub = useHub()
const { t } = useI18n()
const { act, busy } = useAct()
useHead({ title: () => t('friends.title') })
type Card = { name: string, avatarUrl: string | null, relation: 'none' | 'incoming' | 'outgoing' | 'friend' | 'me' | null }
const path = `/friends/links/${encodeURIComponent(String((route.params as { code: string }).code))}`
const who = shallowRef<Card | null>(null)
const gone = ref(false)
api.get<Card>(path).then((r) => { who.value = r }, () => { gone.value = true })
async function join() {
  const r = await act(() => api.post<{ relation: Card['relation'] }>(path))
  if (r && who.value) who.value = { ...who.value, relation: r.relation }
}
</script>
<template>
  <Entrance>
    <template v-if="gone"><h1>{{ $t('friends.linkGone') }}</h1><p>{{ $t('err.bad_link') }}</p><NuxtLink class="btn btn--wide" to="/">{{ $t('c.home') }}</NuxtLink></template>
    <template v-else-if="who"><Face :of="who" :size="96" />
      <template v-if="who.relation === 'friend'"><h1>{{ $t('friends.now', { name: firstName(who.name) }) }}</h1><p>{{ $t('friends.nowText') }}</p><NuxtLink class="btn btn--main btn--wide" to="/">{{ $t('c.home') }}</NuxtLink></template>
      <template v-else-if="who.relation === 'me'"><h1>{{ $t('friends.self') }}</h1><p>{{ $t('friends.callText') }}</p><NuxtLink class="btn btn--wide" to="/friends">{{ $t('friends.title') }}</NuxtLink></template>
      <template v-else><h1>{{ $t('friends.wants', { name: who.name }) }}</h1><p>{{ $t('friends.wantsText') }}</p>
        <button v-if="hub.me" class="btn btn--main btn--wide" :disabled="busy" @click="join">{{ $t('friends.accept') }}</button>
        <NuxtLink v-else class="btn btn--main btn--wide" :to="{ path: '/login', query: { next: route.path } }">{{ $t('login.enter') }}</NuxtLink></template></template>
  </Entrance>
</template>
