<script setup lang="ts">
import { ApiFailure, api } from '~/api/client'
import type { Me } from '~/api/types'
import type { How } from '~/stores/opener'

// Сервер возвращает сюда после привязки Google и других входов
const route = useRoute()
if (route.query.linked || route.query.error) await navigateTo({ path: '/profile/security', query: route.query }, { replace: true })

const hub = useHub()
const opener = useOpener()
const { t, locale, locales, setLocale } = useI18n()
const { act, busy } = useAct()
const words = useErrorText()
useHead({ title: () => t('me.title') })
const me = computed(() => hub.me!)

const form = reactive({ name: me.value.name, handle: me.value.handle, email: me.value.email ?? '' })
const fault = ref<{ at: string, text: string } | null>(null)
const changed = computed(() => form.name.trim() !== me.value.name || form.handle.trim() !== me.value.handle || form.email.trim() !== (me.value.email ?? ''))
const AT: Record<string, string> = { bad_name: 'name', bad_handle: 'handle', handle_taken: 'handle', bad_email: 'email', email_taken: 'email' }
async function save() {
  fault.value = null
  try {
    await hub.edit({ ...(form.name.trim() !== me.value.name && { name: form.name.trim() }), ...(form.handle.trim() !== me.value.handle && { handle: form.handle.trim() }), ...(form.email.trim() !== (me.value.email ?? '') && { email: form.email.trim() }) })
    Object.assign(form, { name: me.value.name, handle: me.value.handle, email: me.value.email ?? '' })
    useUi().say(t('c.saved'))
  }
  catch (e) { fault.value = { at: e instanceof ApiFailure ? AT[e.code] ?? '' : '', text: words(e) } }
}
const at = (f: string) => (fault.value?.at === f ? fault.value.text : null)

/** Портрет ужимаем здесь: снимок с телефона весит мегабайты, а HEIC сервер не читает */
async function shrink(file: File): Promise<Blob> {
  try {
    const image = await createImageBitmap(file)
    const side = Math.min(image.width, image.height)
    const canvas = Object.assign(document.createElement('canvas'), { width: Math.min(800, side), height: Math.min(800, side) })
    canvas.getContext('2d')!.drawImage(image, (image.width - side) / 2, (image.height - side) / 2, side, side, 0, 0, canvas.width, canvas.height)
    return await new Promise<Blob>((ok, no) => canvas.toBlob(b => (b ? ok(b) : no(new Error('blob'))), 'image/jpeg', 0.9))
  }
  catch { return file }
}
async function portrait(e: Event) {
  const el = e.target as HTMLInputElement
  const file = el.files?.[0]
  if (file) await act(async () => hub.set(await api.put<Me>('/me/avatar', await shrink(file))))
  el.value = ''
}
const lang = computed({ get: () => locale.value, set: (l) => { void act(async () => { await hub.edit({ lang: l }); await setLocale(l) }) } })
const services = computed(() => opener.apps?.services.filter(s => s.kind !== 'oidc_only' && opener.hasApp(s.serviceId)) ?? [])
const how = (id: string) => opener.choice[id] ?? 'ask'
function set(id: string, v: How | 'ask') { const next = { ...opener.choice }; if (v === 'ask') Reflect.deleteProperty(next, id); else next[id] = v; opener.choice = next }
</script>
<template>
  <section class="admin__main">
    <div class="admin__head"><h1>{{ $t('me.title') }}</h1></div>
    <div class="who who--me"><Face :of="me" :size="96" /><div><b>{{ me.name }}</b><span>@{{ me.handle }}</span>
      <div class="btns"><label class="btn btn--s" :aria-disabled="busy">{{ $t('me.photo') }}<input class="sr-only" type="file" accept="image/*" @change="portrait"></label><button v-if="me.avatarUrl" class="btn btn--s" :disabled="busy" @click="act(async () => hub.set(await api.del<Me>('/me/avatar')))">{{ $t('me.photoOff') }}</button></div></div></div>
    <form class="group form" @submit.prevent="save">
      <Field v-model="form.name" :label="$t('join.name')" :error="at('name')" autocomplete="name" maxlength="60" />
      <Field v-model="form.handle" :label="$t('join.handle')" :hint="$t('me.handleHint')" :error="at('handle')" autocapitalize="none" spellcheck="false" maxlength="32" />
      <Field v-model="form.email" :label="$t('me.email')" :hint="$t(me.email && !me.emailVerified ? 'me.emailRaw' : 'me.emailHint')" :error="at('email')" type="email" autocomplete="email" />
      <p v-if="fault && !fault.at" class="alert" role="alert">{{ fault.text }}</p>
      <button class="btn btn--main" :disabled="!changed">{{ $t('c.save') }}</button>
    </form>
    <h2 class="sub">{{ $t('me.language') }}</h2>
    <Choice v-model="lang" :label="$t('me.language')" :of="locales.map(l => ({ id: l.code, name: l.name ?? l.code }))" />
    <template v-if="services.length"><h2 class="sub">{{ $t('open.where') }}</h2>
      <div class="group"><div v-for="s in services" :key="s.serviceId" class="line line--big line--choice"><AppIcon :kind="s.kind" :size="44" /><span class="line__t"><b>{{ s.title }}</b></span>
        <Choice :model-value="how(s.serviceId)" :label="s.title" :of="[{ id: 'ask', name: $t('open.ask') }, { id: 'app', name: $t('open.app') }, { id: 'site', name: $t('open.site') }]" @update:model-value="v => set(s.serviceId, v as How | 'ask')" /></div></div>
      <p class="foot">{{ $t('open.here') }}</p></template>
  </section>
</template>
