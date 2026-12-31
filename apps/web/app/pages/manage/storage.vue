<script setup lang="ts">
import type { Storage } from '~/api/types'
import { api } from '~/api/client'
import { nb } from '~/utils/text'

const { t } = useI18n()
const hub = useHub()
const { act, busy } = useAct()
const { bytes, ago, percent } = useFmt()
useHead({ title: () => t('adm.tabs.storage') })
const { data, error, reload } = useData<Storage>('/admin/storage', ['services'])
type Disk = Storage['disks'][number]
type Health = Storage['health'][number]
const used = (d: Disk) => d.totalBytes - d.freeBytes
/** Чужие файлы на том же диске: место занято, но не нами */
const rest = (d: Disk) => Math.max(0, used(d) - d.parts.reduce((n, p) => n + p.bytes, 0))
const kind = (k: string) => (k === 'hub' ? 'hub' : brandOf(`daly${k}`) === 'site' ? brandOf(k) : k)
const part = (p: Disk['parts'][number]) => (p.kind === 'hub' ? t('disk.hub') : `${{ cinema: 'DalyCinema', wave: 'DalyWave', photos: 'DalyPhotos' }[p.kind] ?? p.name}, ${bytes(p.bytes)}`)
const value = (h: Health) => {
  if (h.id === 'login') return h.ms != null ? t('health.ms', { n: h.ms }) : ''
  if (h.id === 'bridge') return t('health.bridge', { n: h.online ?? 0, of: h.total ?? 0 })
  if (h.id === 'backup') return h.at ? ago(h.at) : t('health.never')
  if (h.id === 'cert') return h.days != null ? t('health.days', { n: h.days }, h.days) : t('health.unknown')
  return h.freeBytes != null ? t('health.free', { n: bytes(h.freeBytes) }) : ''
}
const home = ref(hub.boot?.home ?? '')
const rename = () => act(async () => { await api.patch('/admin/home', { name: home.value.trim() }); await hub.load() }, t('c.saved'))
</script>
<template>
  <section class="admin__main">
    <div class="admin__head"><h1>{{ $t('adm.tabs.storage') }}</h1></div>
    <Trouble v-if="error && !data" :of="error" @again="reload" />
    <template v-else-if="data">
      <div class="group"><div v-for="d in data.disks" :key="d.id" class="disk"><div class="disk__head"><b class="cut">{{ d.name ? nb(d.name) : $t('disk.system') }}</b><span class="tn">{{ $t('disk.of', { used: bytes(used(d)), total: bytes(d.totalBytes) }) }}</span></div>
        <div class="meter" role="img" :aria-label="$t('disk.busy', { n: percent(used(d) / d.totalBytes) })"><i v-for="p in d.parts" :key="p.serviceId ?? p.kind" :class="`m--${kind(p.kind)}`" :style="{ width: `${p.bytes / d.totalBytes * 100}%` }" /><i v-if="rest(d)" class="m--rest" :style="{ width: `${rest(d) / d.totalBytes * 100}%` }" /></div>
        <div class="legend"><span v-for="p in d.parts" :key="p.serviceId ?? p.kind"><i :class="`m--${kind(p.kind)}`" />{{ part(p) }}</span><span v-if="rest(d) > d.totalBytes * .005"><i class="m--rest" />{{ $t('disk.rest') }}, {{ bytes(rest(d)) }}</span></div>
        <p v-if="d.warn" class="alert"><Ic n="ph:warning-fill" /><span>{{ d.weeksLeft != null ? $t('disk.weeks', { free: bytes(d.freeBytes), n: d.weeksLeft }, d.weeksLeft) : $t('disk.low', { free: bytes(d.freeBytes) }) }}</span></p></div></div>
      <h2 class="sub">{{ $t('health.title') }}</h2>
      <div class="group"><div v-for="h in data.health" :key="h.id" class="line"><i class="lamp" :data-on="h.state === 'ok'" :data-warn="h.state === 'warn'" :data-bad="h.state === 'down'" /><span class="line__t"><b>{{ $t(`health.${h.id === 'bridge' ? 'services' : h.id}`) }}</b></span><span class="val tn">{{ value(h) }}</span></div></div>
      <h2 class="sub">{{ $t('disk.home') }}</h2>
      <form class="group form form--row" @submit.prevent="rename"><Field v-model="home" :label="$t('setup.home')" :hint="$t('disk.homeHint')" maxlength="40" /><button class="btn" :disabled="busy || !home.trim() || home.trim() === hub.boot?.home">{{ $t('c.save') }}</button></form>
      <p class="foot">DalyHub {{ data.version }}</p>
    </template>
  </section>
</template>
