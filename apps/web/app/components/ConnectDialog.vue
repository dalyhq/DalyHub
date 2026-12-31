<script setup lang="ts">
import type { DockerAbout, NewSite, PairCode, PairState } from '~/api/types'
import { ApiFailure, api } from '~/api/client'
import { clock } from '~/utils/text'

type Tab = 'code' | 'docker' | 'site'
const props = defineProps<{ tab: Tab, kind?: string, serviceId?: string, slotPhotos?: { publicUrl: string, mediaDir: string } | null }>()
const emit = defineEmits<{ close: [] }>()
const open = computed({ get: () => true, set: () => emit('close') })
const { t, te } = useI18n()
const words = useErrorText()
const tab = ref<Tab>(props.tab)
const busy = ref(false)
const fault = ref('')
async function send<T>(run: () => Promise<T>): Promise<T | undefined> {
  busy.value = true
  fault.value = ''
  try { return await run() }
  catch (e) { fault.value = words(e) }
  finally { busy.value = false }
}

// ─── По коду: сервис уже где-то работает ───
const code = shallowRef<PairCode | null>(null)
const seen = shallowRef<PairState | null>(null)
const clocked = useNow({ scheduler: tick => useIntervalFn(tick, 1000) })
const left = computed(() => (code.value ? Math.max(0, new Date(code.value.expiresAt).getTime() - clocked.value.getTime()) : 0))
const newCode = () => send(async () => { seen.value = null; code.value = await api.post<PairCode>('/admin/services/pair-codes', props.serviceId ? { serviceId: props.serviceId } : {}) })
async function look() { if (code.value && left.value > 0 && !done.value) try { seen.value = await api.get<PairState>(`/admin/services/pair-codes/${code.value.code}`) } catch { /* спросим ещё раз */ } }
useIntervalFn(look, 2000)
const service = computed(() => seen.value?.service ?? null)
const done = computed(() => !!service.value?.task?.done && !service.value.task.error)
// Вход и друзья готовы сразу после ответа, мост проверяется отдельно
const STEPS = ['answered', 'login', 'friends', 'shelf'] as const
const passed = (s: typeof STEPS[number]) => !!service.value && (s !== 'shelf' || done.value)
watch(tab, (v) => { fault.value = ''; if (v === 'code' && !code.value) void newCode(); if (v === 'docker' && !docker.value) void about() }, { immediate: false })

// ─── Поставить здесь ───
const docker = shallowRef<DockerAbout | null>(null)
const KINDS = ['dalycinema', 'dalywave', 'dalyphotos'] as const
const TITLES = { dalycinema: 'DalyCinema', dalywave: 'DalyWave', dalyphotos: 'DalyPhotos' }
const SUB = { dalycinema: 'cinema', dalywave: 'wave', dalyphotos: 'photos' }
const PORT = { dalycinema: 8500, dalywave: 8400, dalyphotos: 8650 }
const DIR = { dalycinema: 'cinema', dalywave: 'music', dalyphotos: 'photos' }
const kind = ref<typeof KINDS[number]>(KINDS.find(k => k === props.kind) ?? 'dalycinema')
const form = reactive({ url: '', folder: '', analysis: true })
function guess() {
  const slot = kind.value === 'dalyphotos' ? props.slotPhotos : null
  const root = (docker.value?.mediaDir ?? '/srv/media').replace(/\/$/, '')
  const d = docker.value
  form.url = slot?.publicUrl ?? (d?.domain ? `https://${SUB[kind.value]}.${d.domain}` : d?.host ? `http://${d.host}:${PORT[kind.value]}` : '')
  form.folder = slot?.mediaDir ?? `${root}/${DIR[kind.value]}`
}
watch(kind, guess)
async function about() { try { docker.value = await api.get<DockerAbout>('/admin/docker') } catch { /* покажет сама установка */ } guess() }
const trouble = computed(() => { const x = docker.value?.trouble; return x && kind.value !== 'dalyphotos' ? (te(`err.${x.code}`) ? t(`err.${x.code}`) : x.message) : '' })
async function install() {
  const r = await send(() => api.post<{ id?: string, slot?: boolean }>('/admin/docker/install', { kind: kind.value, publicUrl: form.url.trim(), mediaDir: form.folder.trim(), ...(kind.value === 'dalywave' && { analysis: form.analysis }) }))
  if (!r) return
  useUi().say(t(r.slot ? 'svc.slotDone' : 'svc.installing', { name: TITLES[kind.value] }))
  emit('close')
}

// ─── Свой сайт со входом через Хаб ───
const name = ref('')
const url = ref('')
const back = ref('')
const made = shallowRef<NewSite | null>(null)
const addSite = () => send(async () => {
  if (!/^https?:\/\//.test(back.value.trim())) throw new ApiFailure(400, 'bad_redirect', '')
  made.value = await api.post<NewSite>('/admin/services/apps', { title: name.value.trim(), publicUrl: url.value.trim(), redirectUris: [back.value.trim()] })
})
onMounted(() => { if (tab.value === 'code') void newCode(); else if (tab.value === 'docker') void about() })
</script>
<template>
  <Modal v-model="open" :title="$t(serviceId ? 'pair.again' : 'svc.connectTitle')">
    <div v-if="!serviceId" class="seg seg--3" role="tablist"><button v-for="x in (['code', 'docker', 'site'] as const)" :key="x" role="tab" :aria-selected="tab === x" @click="tab = x">{{ $t(`pair.tab.${x}`) }}</button></div>
    <template v-if="tab === 'code'">
      <p class="lead">{{ $t('pair.lead') }}</p>
      <Copy v-if="code" :text="code.code" code />
      <template v-if="service"><ul class="ticks ticks--run"><li v-for="s in STEPS" :key="s" :data-off="!passed(s)"><b>{{ $t(`pair.step.${s}`) }}</b><span><Ic n="ph:check" /></span></li></ul>
        <p v-if="service.task?.error" class="alert"><Ic n="ph:warning-fill" /><span>{{ $t('err.bridge_silent') }}</span></p>
        <div class="btns"><button class="btn btn--main btn--wide" @click="emit('close')">{{ $t(done ? 'c.done' : 'c.close') }}</button></div></template>
      <template v-else-if="code"><p class="hint" role="status">{{ left ? $t('pair.wait') : $t('pair.expired') }} <span v-if="left" class="tn" aria-hidden="true">{{ clock(left) }}</span></p>
        <div class="btns"><button class="btn" :disabled="busy" @click="newCode">{{ $t('pair.other') }}</button></div></template>
    </template>
    <template v-else-if="tab === 'docker'">
      <div class="pick" role="radiogroup" :aria-label="$t('svc.connectTitle')"><button v-for="k in KINDS" :key="k" type="button" role="radio" :aria-checked="kind === k" :data-on="kind === k" @click="kind = k"><AppIcon :kind="k" :size="44" /><b>{{ $t(`only.${SUB[k]}`) }}</b><span>{{ TITLES[k] }}</span></button></div>
      <p v-if="trouble" class="alert"><Ic n="ph:warning-fill" /><span>{{ trouble }}</span></p>
      <form v-else @submit.prevent="install"><p class="soft">{{ $t(kind === 'dalyphotos' ? 'svc.slotText' : 'pair.dockerLead') }}</p>
        <Field v-model="form.folder" :label="$t(`pair.folder.${DIR[kind]}`)" :hint="$t('pair.folderHint')" spellcheck="false" required />
        <Field v-model="form.url" :label="$t('svc.address')" :hint="$t('pair.addressHint')" placeholder="https://cinema.example.com" type="url" spellcheck="false" required />
        <label v-if="kind === 'dalywave'" class="priv"><span class="line__t"><b>{{ $t('pair.analysis') }}</b><small>{{ $t('pair.analysisText') }}</small></span><Toggle v-model="form.analysis" :label="$t('pair.analysis')" /></label>
        <button class="btn btn--main btn--wide" :disabled="busy">{{ $t(kind === 'dalyphotos' ? 'pair.later' : 'pair.install') }}</button></form>
    </template>
    <template v-else-if="made"><p class="lead">{{ $t('site.done') }}</p>
      <div class="lab"><span>Issuer</span><Copy :text="made.issuer" /></div><div class="lab"><span>Client ID</span><Copy :text="made.clientId" /></div><div class="lab"><span>Client secret</span><Copy :text="made.clientSecret" /></div>
      <button class="btn btn--main btn--wide" @click="emit('close')">{{ $t('c.done') }}</button></template>
    <form v-else @submit.prevent="addSite"><p class="soft">{{ $t('site.lead') }}</p>
      <Field v-model="name" :label="$t('site.name')" maxlength="60" required /><Field v-model="url" :label="$t('svc.address')" placeholder="https://blog.example.com" type="url" spellcheck="false" required />
      <Field v-model="back" :label="$t('svc.redirect')" placeholder="https://blog.example.com/callback" type="url" spellcheck="false" required />
      <button class="btn btn--main btn--wide" :disabled="busy">{{ $t('c.add') }}</button></form>
    <p v-if="fault" class="alert" role="alert"><Ic n="ph:warning-fill" /><span>{{ fault }}</span></p>
  </Modal>
</template>
