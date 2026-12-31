<script setup lang="ts">
import type { OstLink } from '~/api/types'
import { nb } from '~/utils/text'

const { t } = useI18n()
const { percent } = useFmt()
const ui = useUi()
useHead({ title: () => t('adm.tabs.ost') })
const { data, error, reload } = useData<{ items: OstLink[] }>('/admin/ost', ['home'])
const picking = shallowRef<OstLink | null>(null)
</script>
<template>
  <section class="admin__main">
    <div class="admin__head"><h1>{{ $t('adm.tabs.ost') }}</h1><button class="btn" @click="ui.search = true"><Ic n="ph:magnifying-glass" /><span>{{ $t('ost.find') }}</span></button></div>
    <p class="lead">{{ $t('ost.lead') }}</p>
    <Trouble v-if="error && !data" :of="error" @again="reload" />
    <div v-else-if="data && !data.items.length" class="blank"><p>{{ $t('ost.nothing') }}</p></div>
    <div v-else-if="data" class="group"><button v-for="x in data.items" :key="x.serviceId + x.titleId" class="line" @click="picking = x"><Ic n="ph:film-slate" /><span class="line__t"><b class="cut">{{ nb(x.title) }}</b><span class="cut"><Dots :of="[x.album ?? $t('ost.no'), x.pinned ? $t('ost.byYou') : x.album && $t('ost.sure', { n: percent(x.confidence) })]" /></span></span><Ic n="ph:caret-right" class="caret" /></button></div>
    <OstPicker v-if="picking" :service-id="picking.serviceId" :title-id="picking.titleId" :title="picking.title" @close="picking = null" @done="reload" />
  </section>
</template>
