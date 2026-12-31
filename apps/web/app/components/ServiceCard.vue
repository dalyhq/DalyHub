<script setup lang="ts">
import type { Action, Containers, Service } from '~/api/types'
import { ApiFailure, api } from '~/api/client'
import { host, nb } from '~/utils/text'

const props = defineProps<{ of: Service, open: boolean }>()
const emit = defineEmits<{ toggle: [], changed: [], code: [] }>()
const { t, te } = useI18n()
const ui = useUi()
const { copy } = useCopy()
const { act, busy } = useAct()
const { ago, bytes, span, percent } = useFmt()
const s = computed(() => props.of)
const path = computed(() => `/admin/services/${s.value.id}`)
const managed = computed(() => s.value.mode === 'managed')
// Пока сервис ни разу не запустился, перезапускать, копировать и открывать нечего
const here = computed(() => s.value.status !== 'installing')
const running = computed(() => (s.value.task && !s.value.task.done && !s.value.task.error && s.value.task.kind !== 'pair' ? s.value.task : null))
const failed = computed(() => (s.value.task?.error ? s.value.task : null))
// Сервис жив, но манифеста от него не было ни разу: он старше моста и отвечает на запросы Хаба «404»
const old = computed(() => s.value.status === 'warn' && !s.value.version && !failed.value)
const next = computed(() => (s.value.latestVersion && s.value.latestVersion !== s.value.version ? s.value.latestVersion : null))

const STEPS: Partial<Record<string, string[]>> = { install: ['download', 'restart', 'check'], update: ['backup', 'download', 'restart', 'check'] }
const steps = computed(() => STEPS[running.value?.kind ?? ''] ?? [])
const status = computed<[string, string]>(() => {
  if (leaving.value) return ['new', t('svc.doing.remove')]
  if (running.value) return ['new', t(`svc.doing.${running.value.kind}`)]
  if (failed.value && s.value.status !== 'ok') return ['bad', t('svc.st.failed')]
  if (s.value.pendingUrl) return ['new', t('svc.st.address')]
  if (old.value) return ['warn', t('svc.st.old')]
  if (s.value.status === 'ok') return next.value && managed.value ? ['new', t('svc.st.next')] : ['ok', t('svc.st.ok')]
  return [({ down: 'bad', warn: 'warn', stopped: 'off', unknown: 'off', installing: 'new' } as Record<string, string>)[s.value.status]!, t(`svc.st.${s.value.status}`)]
})
const place = computed(() => t(`svc.mode.${s.value.mode}`))
const reason = computed(() => { const e = failed.value; return e ? (te(`err.${e.error}`) ? t(`err.${e.error}`) : e.message ?? '') : '' })

async function run(action: Action, q?: { title: string, text: string }) {
  if (q && !await ui.ask({ ...q, yes: t(`svc.do.${action}`) })) return
  if (await act(async () => { await api.post(`${path.value}/actions/${action}`); return true })) emit('changed')
}
const edit = (patch: Partial<Pick<Service, 'autoUpdate' | 'title' | 'internalUrl' | 'redirectUris'>>) => act(async () => { await api.patch(path.value, patch); emit('changed') })
async function address() {
  const text = t('svc.addressText', { old: host(s.value.url), next: host(s.value.pendingUrl!) })
  if (await ui.ask({ title: t('svc.addressAsk'), text, yes: t('svc.addressYes') })) await act(async () => { await api.post(`${path.value}/address`, { approve: true }); emit('changed') }, t('svc.addressDone'))
}
// Контейнерам нужно время, чтобы дописать своё и остановиться
const leaving = ref(false)
async function remove() {
  if (await ui.ask({ title: t('svc.removeAsk', { name: s.value.title }), text: t(managed.value ? 'svc.removeManaged' : 'svc.removeText'), yes: t('svc.removeYes'), bad: true })) {
    leaving.value = true
    await act(async () => { await api.del(path.value); emit('changed') })
    leaving.value = false
  }
}
const secret = ref('')
async function newSecret() {
  if (!await ui.ask({ title: t('svc.secretAsk'), text: t('svc.secretText'), yes: t('svc.secretNew') })) return
  const r = await act(() => api.post<{ clientSecret: string }>(`${path.value}/secret`))
  if (r) secret.value = r.clientSecret
}
// ─── Подробнее: контейнеры или внутренний адрес ───
const more = ref(false)
const parts = shallowRef<Containers | null>(null)
watch([more, () => s.value.status], async () => { if (more.value && managed.value) try { parts.value = await api.get<Containers>(`${path.value}/containers`) } catch (e) { if (e instanceof ApiFailure) parts.value = null } })
const inside = ref(s.value.internalUrl ?? '')
watch(() => s.value.internalUrl, (v) => { inside.value = v ?? '' })
const uris = ref(s.value.redirectUris.join('\n'))
watch(() => s.value.redirectUris.join('\n'), (v) => { uris.value = v })
const facts = computed(() => {
  const l = s.value.load
  return [l?.uptimeMs != null && [t('svc.uptime'), span(l.uptimeMs)], l?.cpu != null && [t('svc.cpu'), percent(l.cpu)], l?.memoryBytes != null && [t('svc.memory'), bytes(l.memoryBytes)], !l && s.value.lastSeenAt && [t('svc.seen'), ago(s.value.lastSeenAt)]].filter(Boolean) as [string, string][]
})
const stop = () => run('stop', { title: t('svc.stopAsk', { name: s.value.title }), text: t('svc.stopText') })
</script>
<template>
  <article class="group svc" :data-open="open">
    <button class="line line--big" :aria-expanded="open" @click="emit('toggle')"><AppIcon :kind="s.kind" :size="52" /><span class="line__t"><b class="cut">{{ s.title }}</b><span><Dots :of="[place, s.version && $t('svc.version', { v: s.version })]" /></span></span>
      <span class="state" :data-s="status[0]">{{ status[1] }}</span><Ic n="ph:caret-down" class="caret" /></button>
    <template v-if="open">
      <div v-if="s.pendingUrl" class="line line--up"><span class="line__t"><b>{{ $t('svc.moved', { next: host(s.pendingUrl) }) }}</b><span>{{ $t('svc.movedText', { old: host(s.url) }) }}</span></span><button class="btn btn--main btn--s" :disabled="busy" @click="address">{{ $t('svc.addressYes') }}</button></div>
      <div v-if="running" class="line line--up"><span class="line__t"><b>{{ $t(`svc.doing.${running.kind}`) }}</b><span>{{ running.step ? $t(`svc.step.${running.step}`) : $t('svc.queued') }}</span></span><i v-if="steps.length" class="steps"><i v-for="(x, i) in steps" :key="x" :data-on="i <= steps.indexOf(running.step ?? '')" /></i></div>
      <div v-else-if="failed" class="line line--up"><span class="line__t"><b>{{ $t(`svc.failed.${failed.kind}`) }}</b><span>{{ nb(reason) }}</span></span><button v-if="managed && failed.kind !== 'pair'" class="btn btn--s" :disabled="busy" @click="run(failed.kind as Action)">{{ $t('c.again') }}</button></div>
      <div v-if="old" class="line"><span class="line__t"><b>{{ $t('svc.old') }}</b><span>{{ $t('svc.oldText') }}</span></span></div>
      <div v-if="managed && !here" class="line"><span class="line__t"><b>{{ $t('svc.address') }}</b><span><Dots :of="[host(s.url), s.mediaDir && $t('svc.folder', { folder: s.mediaDir })]" /></span></span></div>
      <template v-else-if="managed">
        <div v-if="next && !running" class="line line--up"><span class="line__t"><b>{{ $t('apps.version', { v: next }) }}</b><span>{{ s.releaseNote ? nb(s.releaseNote) : $t('svc.nextText') }}</span></span><button class="btn btn--main btn--s" :disabled="busy" @click="run('update')">{{ $t('svc.do.update') }}</button></div>
        <div class="line"><span class="line__t"><b>{{ $t('svc.auto') }}</b><span>{{ $t('svc.autoText') }}</span></span><Toggle :model-value="s.autoUpdate" :label="$t('svc.auto')" :disabled="busy" @update:model-value="v => edit({ autoUpdate: v })" /></div>
        <div class="line"><span class="line__t"><b>{{ $t('svc.backup') }}</b><span><Dots :of="s.lastBackupAt ? [ago(s.lastBackupAt), s.lastBackupBytes && bytes(s.lastBackupBytes)] : [$t('svc.backupNone')]" /></span></span><button class="btn btn--s" :disabled="busy || !!running" @click="run('backup')">{{ $t('svc.do.backup') }}</button></div>
        <div class="line"><span class="line__t"><b>{{ $t('svc.containers') }}</b><span><Dots :of="[s.mediaDir && $t('svc.folder', { folder: s.mediaDir }), s.port && $t('svc.port', { n: String(s.port) })]" /></span></span>
          <button v-if="s.status === 'stopped'" class="btn btn--main btn--s" :disabled="busy || !!running" @click="run('start')">{{ $t('svc.do.start') }}</button>
          <button v-else class="btn btn--s" :disabled="busy || !!running" @click="run('restart', { title: $t('svc.restartAsk', { name: s.title }), text: $t('svc.restartText') })">{{ $t('svc.do.restart') }}</button></div>
      </template>
      <template v-else-if="s.mode === 'paired'">
        <div class="line"><span class="line__t"><b>{{ $t('svc.paired') }}</b><span>{{ $t('svc.pairedText') }}</span></span><button class="btn btn--s" @click="emit('code')">{{ $t('svc.newCode') }}</button></div>
        <div class="line"><span class="line__t"><b>{{ next ? $t('svc.nextThere', { v: next }) : $t('svc.updates') }}</b><span>{{ $t('svc.updatesText') }}</span></span></div>
      </template>
      <template v-else>
        <div class="line"><span class="line__t"><b>Client ID</b><span class="cut mono">{{ s.clientId }}</span></span><button class="round round--s" :aria-label="$t('c.copy')" @click="copy(s.clientId!)"><Ic n="ph:copy" /></button><button class="btn btn--s" :disabled="busy" @click="newSecret">{{ $t('svc.secretNew') }}</button></div>
        <div v-if="secret" class="line line--col"><span class="line__t"><b>{{ $t('svc.secretOnce') }}</b></span><Copy :text="secret" /></div>
        <form class="line line--col" @submit.prevent="edit({ redirectUris: uris.split('\n').map(x => x.trim()).filter(Boolean) })"><label class="lab"><span>{{ $t('svc.redirects') }}</span><textarea v-model="uris" class="field area" rows="2" spellcheck="false" /></label><button v-if="uris !== s.redirectUris.join('\n')" class="btn btn--s" :disabled="busy">{{ $t('c.save') }}</button></form>
      </template>
      <div v-if="here" class="line"><span class="line__t"><b>{{ $t('svc.address') }}</b><span class="cut">{{ host(s.url) }}</span></span><button class="round round--s" :aria-label="$t('svc.addressCopy')" @click="copy(s.url)"><Ic n="ph:copy" /></button><a class="btn btn--s" :href="s.url" target="_blank" rel="noopener">{{ $t('svc.openSite') }}</a></div>
      <dl v-if="facts.length" class="facts"><div v-for="[k, v] in facts" :key="k"><dt>{{ k }}</dt><dd>{{ v }}</dd></div></dl>
      <div class="svc__more"><button class="link" :aria-expanded="more" @click="more = !more">{{ $t(more ? 'svc.less' : 'svc.more') }}</button></div>
      <template v-if="more">
        <div v-for="h in s.health" :key="h.id" class="line line--thin"><i class="lamp" :data-on="h.state === 'ok'" :data-warn="h.state === 'warn'" :data-bad="h.state === 'down'" /><span class="line__t"><b>{{ nb(h.name) }}</b><span v-if="h.note">{{ nb(h.note) }}</span></span></div>
        <div v-for="p in parts?.parts" :key="p.role" class="line line--thin"><i class="lamp" :data-on="p.running && p.healthy !== false" :data-bad="!p.running" /><span class="line__t"><b class="mono">{{ p.role }}</b></span><span v-if="p.startedAt" class="val">{{ ago(p.startedAt) }}</span></div>
        <form v-if="s.mode === 'paired'" class="line line--col" @submit.prevent="edit({ internalUrl: inside.trim() })"><Field v-model="inside" :label="$t('svc.inside')" :hint="$t('svc.insideText')" placeholder="http://192.168.1.20:8500" inputmode="url" spellcheck="false" /><button v-if="inside.trim() !== (s.internalUrl ?? '')" class="btn btn--s" :disabled="busy">{{ $t('c.save') }}</button></form>
        <div class="line btns"><button v-if="managed && here && s.status !== 'stopped'" class="btn btn--s" :disabled="busy || !!running" @click="stop">{{ $t('svc.do.stop') }}</button><button class="btn btn--s btn--drop" :disabled="busy || !!running" @click="remove">{{ $t('svc.remove') }}</button></div>
      </template>
    </template>
  </article>
</template>
