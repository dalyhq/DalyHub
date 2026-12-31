<script setup lang="ts">
const { t } = useI18n()
const hub = useHub()
const { act, busy } = useAct()
const { time, date } = useFmt()
useHead({ title: () => t('me.tabs.privacy') })
const until = computed(() => (hub.hidden ? hub.me!.privateUntil! : null))
/** Дальше года — это «пока не выключу» */
const forever = computed(() => !!until.value && new Date(until.value).getTime() - Date.now() > 31536e6)
const today = computed(() => !!until.value && new Date(until.value).toDateString() === new Date().toDateString())
const hide = (on: boolean, hours?: number) => act(() => hub.hide(on, hours), t(on ? 'me.hiddenOn' : 'me.hiddenOff'))
</script>
<template>
  <section class="admin__main">
    <div class="admin__head"><h1>{{ $t('me.tabs.privacy') }}</h1></div>
    <div class="group"><div class="line line--big"><Ic n="ph:eye-slash" /><span class="line__t"><b>{{ $t('me.private') }}</b><span>{{ until ? (forever ? $t('priv.forever') : $t('priv.until', { when: today ? time(until) : date(until) })) : $t('priv.text') }}</span></span><Toggle :model-value="hub.hidden" :label="$t('me.private')" :disabled="busy" @update:model-value="v => hide(v)" /></div>
      <div v-if="!hub.hidden" class="line line--choice"><span class="line__t"><b>{{ $t('priv.for') }}</b></span><div class="btns"><button v-for="h in [2, 8, 24]" :key="h" class="btn btn--s" :disabled="busy" @click="hide(true, h)">{{ $t('priv.hours', { n: h }, h) }}</button></div></div></div>
    <h2 class="sub">{{ $t('priv.seen') }}</h2>
    <ul class="group ticks"><li><Ic n="ph:check" /><b>{{ $t('priv.see1') }}</b></li><li><Ic n="ph:check" /><b>{{ $t('priv.see2') }}</b></li><li><Ic n="ph:check" /><b>{{ $t('priv.see3') }}</b></li><li data-off="true"><Ic n="ph:x" /><b>{{ $t('priv.hide1') }}</b></li><li data-off="true"><Ic n="ph:x" /><b>{{ $t('priv.hide2') }}</b></li></ul>
  </section>
</template>
