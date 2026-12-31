<script setup lang="ts">
import type { Invited } from '~/api/types'
import { ApiFailure, api } from '~/api/client'
import { firstName, nb } from '~/utils/text'

definePageMeta({ layout: 'bare' })
const route = useRoute()
const hub = useHub()
const { t } = useI18n()
const { act, busy } = useAct()
const words = useErrorText()
useHead({ title: () => t('invite.title') })
const code = String((route.params as { code: string }).code)
/** Открытая регистрация — тот же экран без приглашения */
const open = code === 'new' && hub.boot?.openRegistration
const from = shallowRef<Invited | null>(null)
const gone = ref('')
if (!open) api.get<Invited>(`/invites/${encodeURIComponent(code)}`).then((r) => { from.value = r }, (e) => { gone.value = e instanceof ApiFailure && e.status === 404 ? words('bad_invite') : words(e) })
async function accept() { if (await act(async () => { await api.post(`/invites/${encodeURIComponent(code)}/accept`); return true })) location.href = '/' }
</script>
<template>
  <Entrance v-slot="{ home }">
    <template v-if="gone"><h1>{{ $t('invite.gone') }}</h1><p>{{ gone }}</p><NuxtLink class="btn btn--wide" to="/">{{ $t('c.home') }}</NuxtLink></template>
    <template v-else-if="from || open">
      <Face v-if="from" :of="from" :size="72" />
      <h1>{{ from ? $t('invite.from', { name: firstName(from.name), home: nb(home) }) : home }}</h1>
      <p v-if="from?.services.length">{{ $t('invite.gives') }}</p>
      <ul v-if="from?.services.length" class="given"><li v-for="s in from.services" :key="s.title"><AppIcon :kind="s.kind" :size="44" /><b>{{ s.title }}</b></li></ul>
      <button v-if="hub.me && from" class="btn btn--main btn--wide" :disabled="busy" @click="accept">{{ $t('invite.accept', { name: hub.me.name }) }}</button>
      <JoinForm v-else :ticket="{ invite: open ? undefined : code }" :error="typeof route.query.error === 'string' ? route.query.error : undefined" />
      <NuxtLink v-if="!hub.me" class="link" :to="{ path: '/login', query: open ? {} : { next: route.path } }">{{ $t('invite.have') }}</NuxtLink>
    </template>
  </Entrance>
</template>
