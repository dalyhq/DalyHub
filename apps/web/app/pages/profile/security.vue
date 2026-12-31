<script setup lang="ts">
import type { MyApp, Security } from '~/api/types'
import { ApiFailure, api } from '~/api/client'
import { host } from '~/utils/text'

const route = useRoute()
const hub = useHub()
const ui = useUi()
const { t } = useI18n()
const { act, busy } = useAct()
const words = useErrorText()
const passkey = usePasskey()
const { ago, date } = useFmt()
useHead({ title: () => t('me.tabs.security') })
const { data, error, reload } = useData<Security>('/me/security', ['me'])
const { data: apps, reload: reloadApps } = useData<{ items: MyApp[] }>('/me/apps', ['me'])
onMounted(() => {
  if (route.query.linked) ui.say(t('sec.linked'))
  else if (typeof route.query.error === 'string') ui.say(words(route.query.error))
  if (route.query.linked || route.query.error) void navigateTo(route.path, { replace: true })
})
const NAMES = { google: 'Google', apple: 'Apple', discord: 'Discord', telegram: 'Telegram', twitch: 'Twitch' }
async function addKey() {
  if (busy.value) return
  busy.value = true
  try { await passkey.add(); await reload(); ui.say(t('sec.keyAdded')) }
  catch (e) { if (!(e instanceof Dismissed)) ui.say(words(e)) }
  finally { busy.value = false }
}
async function drop(path: string, title: string, text = t('sec.dropText')) { if (await ui.ask({ title, text, yes: t('c.remove'), bad: true })) await act(async () => { await api.del(path); await Promise.all([reload(), reloadApps()]) }) }
// ─── Пароль ───
const open = ref(false)
const pass = reactive({ current: '', password: '' })
const fault = ref<{ at: 'current' | 'password', text: string } | null>(null)
async function savePassword() {
  fault.value = null
  try {
    await api.put('/me/password', { ...(data.value?.hasPassword && { current: pass.current }), password: pass.password })
    open.value = false
    Object.assign(pass, { current: '', password: '' })
    await reload()
    ui.say(t('sec.passwordSaved'))
  }
  catch (e) { fault.value = { at: e instanceof ApiFailure && e.code === 'wrong_password' ? 'current' : 'password', text: words(e instanceof ApiFailure && e.code === 'wrong_password' ? 'wrong_current' : e) } }
}
const KIND: Record<string, string> = { web: 'ph:browser', tv: 'ph:television-simple', app: 'ph:device-mobile' }
</script>
<template>
  <section class="admin__main">
    <div class="admin__head"><h1>{{ $t('me.tabs.security') }}</h1></div>
    <Trouble v-if="error && !data" :of="error" @again="reload" />
    <template v-else-if="data">
      <h2 class="sub sub--first">{{ $t('sec.keys') }}</h2>
      <div class="group">
        <div v-for="k in data.passkeys" :key="k.id" class="line"><Ic n="ph:fingerprint" /><span class="line__t"><b class="cut">{{ k.label }}</b><span>{{ k.lastUsedAt ? $t('sec.used', { when: ago(k.lastUsedAt) }) : $t('sec.added', { when: date(k.createdAt) }) }}</span></span><button class="round round--s" :aria-label="`${$t('c.remove')}: ${k.label}`" @click="drop(`/me/passkeys/${k.id}`, $t('sec.dropKey', { name: k.label }))"><Ic n="ph:trash" /></button></div>
        <div class="line"><span class="line__t"><b>{{ $t(data.passkeys.length ? 'sec.keyMore' : 'sec.keyNone') }}</b><span>{{ $t(passkey.ready.value ? 'sec.keyText' : 'sec.keyOff') }}</span></span><button v-if="passkey.ready.value" class="btn btn--s" :disabled="busy" @click="addKey">{{ $t('c.add') }}</button></div>
        <div class="line"><span class="line__t"><b>{{ $t('join.password') }}</b><span>{{ $t(data.hasPassword ? 'sec.passwordOn' : 'sec.passwordOff') }}</span></span><button class="btn btn--s" @click="open = true">{{ $t(data.hasPassword ? 'c.change' : 'c.add') }}</button></div>
      </div>
      <template v-if="data.identities.length || hub.boot?.providers.length"><h2 class="sub">{{ $t('sec.others') }}</h2>
        <div class="group"><div v-for="x in data.identities" :key="x.id" class="line"><span class="line__t"><b>{{ NAMES[x.provider] }}</b><span class="cut">{{ x.name ?? $t('sec.added', { when: date(x.createdAt) }) }}</span></span><button class="round round--s" :aria-label="`${$t('c.remove')}: ${NAMES[x.provider]}`" @click="drop(`/me/identities/${x.id}`, $t('sec.dropLogin', { name: NAMES[x.provider] }))"><Ic n="ph:trash" /></button></div>
          <div v-if="hub.boot!.providers.some(p => !data!.identities.some(x => x.provider === p))" class="line"><span class="line__t"><b>{{ $t('sec.link') }}</b><span>{{ $t('sec.linkText') }}</span></span><Providers :query="{ link: '1' }" :known="data.identities.map(x => x.provider)" /></div></div></template>
      <h2 class="sub">{{ $t('sec.devices') }}</h2>
      <div class="group"><div v-for="s in data.sessions" :key="s.id" class="line"><Ic :n="KIND[s.kind] ?? 'ph:browser'" /><span class="line__t"><b class="cut">{{ s.deviceName ?? s.platform ?? $t('sec.browser') }}</b><span><Dots :of="[s.current ? $t('sec.current') : ago(s.lastSeenAt), s.ipHint]" /></span></span>
        <button v-if="!s.current" class="btn btn--s" :disabled="busy" @click="act(async () => { await api.del(`/me/sessions/${s.id}`); await reload() })">{{ $t('sec.end') }}</button></div></div>
      <button v-if="data.sessions.length > 1" class="link" :disabled="busy" @click="act(async () => { await api.del('/me/sessions'); await reload() }, $t('sec.endedAll'))">{{ $t('sec.endAll') }}</button>
      <template v-if="apps?.items.length"><h2 class="sub">{{ $t('sec.apps') }}</h2>
        <div class="group"><div v-for="a in apps.items" :key="a.id" class="line"><AppIcon :kind="a.kind" :size="44" /><span class="line__t"><b class="cut">{{ a.name }}</b><span class="cut"><Dots :of="[a.url && host(a.url), a.lastUsedAt && ago(a.lastUsedAt)]" /></span></span><button class="btn btn--s" :disabled="busy" @click="drop(`/me/apps/${a.id}`, $t('sec.dropApp', { name: a.name }), $t('sec.dropAppText'))">{{ $t('sec.end') }}</button></div></div></template>
    </template>
    <Modal v-model="open" :title="$t(data?.hasPassword ? 'sec.passwordNew' : 'sec.passwordAdd')">
      <form @submit.prevent="savePassword"><input type="text" autocomplete="username" :value="hub.me!.handle" hidden>
        <Field v-if="data?.hasPassword" v-model="pass.current" :label="$t('sec.passwordOld')" :error="fault?.at === 'current' ? fault.text : null" type="password" autocomplete="current-password" required />
        <Field v-model="pass.password" :label="$t('sec.passwordNew')" :hint="$t('join.passwordHint')" :error="fault?.at === 'password' ? fault.text : null" type="password" autocomplete="new-password" minlength="8" maxlength="200" required />
        <button class="btn btn--main btn--wide">{{ $t('c.save') }}</button></form>
    </Modal>
  </section>
</template>
