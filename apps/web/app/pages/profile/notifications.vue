<script setup lang="ts">
import type { PushState, Topic } from '~/api/types'
import { api } from '~/api/client'

const { t, te } = useI18n()
const hub = useHub()
const ui = useUi()
const push = usePush()
const { act, busy } = useAct()
useHead({ title: () => t('me.tabs.notifications') })
const { data: state, reload } = useData<PushState>('/push', ['notifications'])
const { data: topics } = useData<{ items: Topic[] }>('/notifications/topics', ['services'])
const mine = computed(() => state.value?.devices.find(d => d.kind === 'web' && d.current))

// Сервер помнит, что выключено: новые виды уведомлений приходят сами
const key = (x: Topic) => x.topic
const on = (x: Topic) => !hub.me!.notifyOff.includes(key(x))
const flip = (x: Topic, v: boolean) => act(() => hub.edit({ notifyOff: v ? hub.me!.notifyOff.filter(k => k !== key(x)) : [...hub.me!.notifyOff, key(x)] }))
const groups = computed(() => {
  const out: { title: string, items: Topic[] }[] = []
  for (const x of topics.value?.items ?? []) { const title = x.title ?? 'DalyHub'; (out.find(g => g.title === title) ?? out[out.push({ title, items: [] }) - 1]!).items.push(x) }
  return out
})
const name = (x: Topic) => (te(`topic.${x.topic}`) ? t(`topic.${x.topic}`) : x.topic)

const enable = () => act(async () => { if (await push.enable(state.value!)) await reload(); else ui.say(t('push.denied')) })
const telegram = () => act(async () => { const r = await api.post<{ url: string }>('/push/telegram'); window.open(r.url, '_blank', 'noopener') })
const drop = (id: string, own: boolean) => act(async () => { if (own) await push.forget(); await api.del(`/push/${id}`); await reload() })

// ─── Тихие часы ───
const zone = Intl.DateTimeFormat().resolvedOptions().timeZone
const quiet = computed(() => hub.me!.quietHours)
const setQuiet = (patch: { from?: string, to?: string } | null) => act(() => hub.edit({ quietHours: patch && { from: '23:00', to: '08:00', ...quiet.value, ...patch, zone, offset: -new Date().getTimezoneOffset() } }))
const DEVICE: Record<string, string> = { web: 'ph:browser', telegram: 'ph:telegram-logo', apns: 'ph:device-mobile' }
</script>
<template>
  <section class="admin__main">
    <div class="admin__head"><h1>{{ $t('me.tabs.notifications') }}</h1></div>
    <h2 class="sub sub--first">{{ $t('push.where') }}</h2>
    <div class="group">
      <div v-if="!mine" class="line"><Ic n="ph:browser" /><span class="line__t"><b>{{ $t('push.here') }}</b><span>{{ $t(push.barrier ? `push.barrier.${push.barrier}` : 'push.hereText') }}</span></span><button v-if="!push.barrier && state" class="btn btn--main btn--s" :disabled="busy" @click="enable">{{ $t('push.on') }}</button></div>
      <div v-for="d in state?.devices" :key="d.id" class="line"><Ic :n="DEVICE[d.kind]!" /><span class="line__t"><b class="cut">{{ d.label || $t('sec.browser') }}</b><span>{{ d.lastError ? $t('push.broken') : d.current ? $t('push.current') : $t('push.works') }}</span></span>
        <button class="btn btn--s" :disabled="busy" @click="act(() => api.post(`/push/${d.id}/test`), $t('push.tested'))">{{ $t('push.test') }}</button><button class="round round--s" :aria-label="`${$t('c.remove')}: ${d.label}`" :disabled="busy" @click="drop(d.id, d.current)"><Ic n="ph:trash" /></button></div>
      <div v-if="state?.telegram && !state.devices.some(d => d.kind === 'telegram')" class="line"><Ic n="ph:telegram-logo" /><span class="line__t"><b>Telegram</b><span>{{ $t('push.telegram') }}</span></span><button class="btn btn--s" :disabled="busy" @click="telegram">{{ $t('push.on') }}</button></div>
    </div>
    <h2 class="sub">{{ $t('push.quiet') }}</h2>
    <div class="group"><div class="line"><span class="line__t"><b>{{ $t('push.quietOn') }}</b><span>{{ $t('push.quietText') }}</span></span><Toggle :model-value="!!quiet" :label="$t('push.quietOn')" @update:model-value="v => setQuiet(v ? {} : null)" /></div>
      <div v-if="quiet" class="line hours"><label>{{ $t('push.from') }}<input class="field tn" type="time" :value="quiet.from" @change="e => setQuiet({ from: (e.target as HTMLInputElement).value || '23:00' })"></label><label>{{ $t('push.to') }}<input class="field tn" type="time" :value="quiet.to" @change="e => setQuiet({ to: (e.target as HTMLInputElement).value || '08:00' })"></label></div></div>
    <h2 class="sub">{{ $t('push.what') }}</h2>
    <div v-for="g in groups" :key="g.title" class="group"><h3 class="group__t">{{ g.title }}</h3><div v-for="x in g.items" :key="`${x.service}${x.topic}`" class="line"><span class="line__t"><b>{{ name(x) }}</b></span><Toggle :model-value="on(x)" :label="name(x)" @update:model-value="v => flip(x, v)" /></div></div>
  </section>
</template>
