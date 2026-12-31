<script setup lang="ts">
import type { Agent, Machine } from '~/api/types'
import { api } from '~/api/client'

/** Работает только один компьютер, остальные ждут. `shared` — выбор для всего дома, иначе — для себя */
const props = defineProps<{ shared?: boolean }>()
const { t } = useI18n()
const ui = useUi()
const { act, busy } = useAct()
const { ago } = useFmt()
const { data, error, reload } = useData<Agent>('/agent', ['agent'])
const chosen = (m: Machine) => (props.shared ? m.shared : m.primary)
const lead = computed(() => data.value?.machines.find(chosen))
const pick = (id: string) => { const m = data.value?.machines.find(x => x.id === id); if (m && !chosen(m)) void act(async () => { await api.post(`/agent/machines/${id}/${props.shared ? 'shared' : 'primary'}`); await reload() }, t('agent.now', { name: m.name })) }
const state = (m: Machine) => (!m.online ? (m.lastConnectedAt ? t('agent.seen', { when: ago(m.lastConnectedAt) }) : t('agent.never')) : chosen(m) ? t('agent.through', { app: m.hostApp ?? 'Daly' }) : t('agent.waits'))
async function forget(m: Machine) { if (await ui.ask({ title: t('agent.forgetAsk', { name: m.name }), text: t('agent.forgetText'), yes: t('c.remove'), bad: true })) await act(async () => { await api.del(`/agent/machines/${m.id}`); await reload() }) }
const rights = computed(() => lead.value && [{ id: 'internet', on: true }, { id: 'home', on: lead.value.homeNetwork }, { id: 'computer', on: lead.value.thisComputer }])
const icon = (os: string) => (/mac/i.test(os) ? 'ph:desktop-tower' : /windows/i.test(os) ? 'ph:windows-logo' : 'ph:linux-logo')
</script>
<template>
  <Trouble v-if="error && !data" :of="error" @again="reload" />
  <template v-else-if="data">
    <div v-if="!data.machines.length" class="blank"><p>{{ $t('agent.how') }}</p><NuxtLink class="btn btn--s" to="/apps">{{ $t('apps.title') }}</NuxtLink></div>
    <div v-else class="group radios" role="radiogroup" :aria-label="$t('agent.title')">
      <div v-for="m in data.machines" :key="m.id" class="line line--big"><button class="pickline" role="radio" :aria-checked="chosen(m)" :disabled="busy || (!m.online && !chosen(m))" @click="pick(m.id)"><span class="ghosticon"><Ic :n="icon(m.os)" /></span><span class="line__t"><b class="cut">{{ m.name }}</b><span><Dots :of="[m.os, state(m)]" /></span></span><i class="radio" /></button>
        <button v-if="!m.online" class="round round--s" :aria-label="`${$t('c.remove')}: ${m.name}`" @click="forget(m)"><Ic n="ph:trash" /></button></div></div>
    <template v-if="lead && rights"><h2 class="sub">{{ $t('agent.rights') }}</h2>
      <div class="group"><div v-for="r in rights" :key="r.id" class="line"><span class="line__t"><b>{{ $t(`agent.may.${r.id}.title`) }}</b><span>{{ $t(`agent.may.${r.id}.text`) }}</span></span><span class="state" :data-s="r.on ? 'ok' : 'off'">{{ $t(r.on ? 'agent.allowed' : 'agent.closed') }}</span></div></div>
      <p class="foot">{{ $t('agent.rightsText', { name: lead.name }) }}</p></template>
  </template>
</template>
