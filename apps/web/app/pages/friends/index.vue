<script setup lang="ts">
import type { Friend, Friends } from '~/api/types'
import { api } from '~/api/client'
import { firstName, nb } from '~/utils/text'

const { t } = useI18n()
const ui = useUi()
const opener = useOpener()
const { act, busy } = useAct()
const { ago } = useFmt()
useHead({ title: () => t('friends.title') })
const { data, error, reload } = useData<Friends>('/friends', ['friends'])
const link = shallowRef('')
api.get<{ url: string }>('/friends/link').then((r) => { link.value = r.url }, () => {})
const add = (f: Friend) => act(async () => { await api.put(`/friends/${f.id}`); await reload() }, t('friends.added', { name: firstName(f.name) }))
const drop = (f: Friend) => act(async () => { await api.del(`/friends/${f.id}`); await reload() })
async function remove(f: Friend) { if (await ui.ask({ title: t('friends.removeAsk'), text: t('friends.removeText', { name: f.name }), yes: t('friends.remove'), bad: true })) await drop(f) }
async function renew() {
  if (await ui.ask({ title: t('friends.renewAsk'), text: t('friends.renewText'), yes: t('friends.renew') })) await act(async () => { link.value = (await api.post<{ url: string }>('/friends/link')).url })
}
const share = async () => { try { await navigator.share({ url: link.value }) } catch { /* передумали */ } }
const canShare = 'share' in navigator && /iPhone|iPad|Android/.test(navigator.userAgent)
</script>
<template>
  <main class="page page--narrow"><h1>{{ $t('friends.title') }}</h1>
    <section class="group call"><h2>{{ $t('friends.call') }}</h2><p class="soft">{{ $t('friends.callText') }}</p><Copy v-if="link" :text="link" />
      <div class="btns"><button v-if="canShare" class="btn btn--s" @click="share">{{ $t('friends.share') }}</button><button class="btn btn--s" :disabled="busy" @click="renew">{{ $t('friends.renew') }}</button></div></section>
    <Trouble v-if="error && !data" :of="error" @again="reload" />
    <template v-else-if="data">
      <template v-if="data.incoming.length"><h2 class="sub">{{ $t('friends.incoming') }}</h2>
        <div class="group"><div v-for="f in data.incoming" :key="f.id" class="line line--big line--friend"><Face :of="f" :size="52" /><span class="line__t"><b class="cut">{{ f.name }}</b><span class="cut">@{{ f.handle }}</span></span>
          <button class="btn btn--main btn--s" :disabled="busy" @click="add(f)">{{ $t('friends.accept') }}</button><button class="btn btn--s" :disabled="busy" @click="drop(f)">{{ $t('friends.refuse') }}</button></div></div></template>
      <template v-if="data.friends.length"><h2 class="sub">{{ $t('friends.mine') }}</h2>
        <div class="group"><div v-for="f in data.friends" :key="f.id" class="line line--big line--friend"><Face :of="f" :size="52" /><span class="line__t"><b class="cut">{{ f.name }}</b><span class="cut">{{ f.presence ? nb(f.presence.label) : f.lastSeenAt ? ago(f.lastSeenAt) : `@${f.handle}` }}</span></span>
          <button v-if="f.presence?.roomUrl" class="btn btn--s" @click="opener.open({ serviceId: f.presence.serviceId, appUrl: f.presence.appUrl, webUrl: f.presence.roomUrl })">{{ $t('friends.join') }}</button>
          <button class="round round--s" :aria-label="`${$t('friends.remove')}: ${f.name}`" :disabled="busy" @click="remove(f)"><Ic n="ph:user-minus" /></button></div></div></template>
      <template v-if="data.outgoing.length"><h2 class="sub">{{ $t('friends.outgoing') }}</h2>
        <div class="group"><div v-for="f in data.outgoing" :key="f.id" class="line line--big line--friend"><Face :of="f" :size="52" /><span class="line__t"><b class="cut">{{ f.name }}</b><span class="cut">@{{ f.handle }}</span></span><button class="btn btn--s" :disabled="busy" @click="drop(f)">{{ $t('friends.cancel') }}</button></div></div></template>
      <div v-if="!data.friends.length && !data.incoming.length && !data.outgoing.length" class="blank"><p>{{ $t('home.alone') }}</p></div>
    </template>
  </main>
</template>
