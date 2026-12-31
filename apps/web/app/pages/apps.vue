<script setup lang="ts">
import type { Agent, Apps, Build, Platform } from '~/api/types'
import { platform } from '~/utils/device'
import { nb } from '~/utils/text'

const { t } = useI18n()
const { bytes } = useFmt()
useHead({ title: () => t('apps.title') })
const { data, error, reload } = useData<Apps>('/apps', ['services'])
const { data: agent } = useData<Agent>('/agent', ['agent'])

const here = platform()
const ALL: { id: Platform, name: string, icon: string }[] = [
  { id: 'mac', name: 'Mac', icon: 'ph:laptop' }, { id: 'windows', name: 'Windows', icon: 'ph:windows-logo' }, { id: 'linux', name: 'Linux', icon: 'ph:linux-logo' },
  { id: 'ios', name: 'iPhone, iPad', icon: 'ph:device-mobile' }, { id: 'android', name: 'Android', icon: 'ph:android-logo' },
  { id: 'appletv', name: 'Apple TV', icon: 'ph:television-simple' }, { id: 'androidtv', name: 'Android TV', icon: 'ph:television' }, { id: 'web', name: t('apps.web'), icon: 'ph:browser' },
]
const services = computed(() => data.value?.services.filter(s => s.builds.length) ?? [])
const of = (service: { builds: Build[] }, id: Platform) => service.builds.find(b => b.platform === id)
const mine = computed(() => services.value.filter(s => of(s, here)))
const rest = computed(() => ALL.filter(p => p.id !== here && services.value.some(s => of(s, p.id))))
// «AppImage» — не версия, у него «и новее» не бывает
const since = (os: string) => nb(/\d$/.test(os) ? t('apps.since', { os }) : os)
const facts = (b: Build) => [b.version && t('apps.version', { v: b.version }), b.sizeBytes && bytes(b.sizeBytes), b.needs && since(b.needs)]
const label = (b: Build) => b.store ?? t(b.platform === 'web' ? 'apps.open' : 'apps.get')
const lead = computed(() => agent.value?.machines.find(m => m.primary) ?? agent.value?.machines[0])
</script>
<template>
  <main class="page"><h1>{{ $t('apps.title') }}</h1>
    <Trouble v-if="error && !data" :of="error" @again="reload" />
    <template v-else-if="data">
      <div v-if="!services.length" class="blank"><p>{{ $t('apps.nothing') }}</p></div>
      <template v-if="mine.length">
        <h2 class="sub">{{ $t(`apps.for.${here}`) }}</h2>
        <div class="here"><article v-for="(s, i) in mine" :key="s.serviceId"><AppIcon :kind="s.kind" :size="72" /><div><b>{{ s.title }}</b><span><Dots :of="facts(of(s, here)!)" /></span></div>
          <a class="btn" :class="{ 'btn--main': !i }" :href="of(s, here)!.url" target="_blank" rel="noopener">{{ label(of(s, here)!) }}</a></article></div>
      </template>
      <section v-if="services.length" class="agent"><div class="agent__text"><h2>{{ $t('agent.title') }}</h2><p>{{ $t('agent.about') }}</p></div>
        <div class="agent__mac"><template v-if="lead"><div class="agent__head"><Ic n="ph:desktop-tower" /><div><b class="cut">{{ lead.name }}</b><span>{{ lead.online ? $t(lead.followers.length ? 'agent.heldNext' : 'agent.held', { app: lead.hostApp ?? 'Daly', next: lead.followers[0] }) : $t('agent.asleep') }}</span></div><i class="lamp" :data-on="lead.online" /></div>
          <NuxtLink class="agent__more" to="/profile/agent">{{ $t('agent.mine') }}<Ic n="ph:caret-right" /></NuxtLink></template>
          <p v-else-if="agent" class="agent__none">{{ $t('agent.how') }}</p></div></section>
      <template v-if="rest.length">
        <h2 class="sub">{{ $t('apps.others') }}</h2>
        <ul class="plats" :style="{ '--n': services.length }"><li class="plats__head"><span /><span v-for="s in services" :key="s.serviceId">{{ s.title }}</span></li>
          <li v-for="p in rest" :key="p.id"><Ic :n="p.icon" /><div><b>{{ p.name }}</b><span>{{ since(services.map(s => of(s, p.id)?.needs).find(Boolean) ?? '') }}</span></div>
            <div v-for="s in services" :key="s.serviceId" class="get"><em>{{ s.title }}</em><a v-if="of(s, p.id)" class="btn btn--s" :href="of(s, p.id)!.url" target="_blank" rel="noopener">{{ label(of(s, p.id)!) }}</a><span v-else class="none">{{ $t('apps.none') }}</span></div></li></ul>
      </template>
      <NuxtLink class="tvlink" to="/tv"><Ic n="ph:television-simple" /><span>{{ $t('apps.tv') }}</span><Ic n="ph:caret-right" /></NuxtLink>
    </template>
  </main>
</template>
