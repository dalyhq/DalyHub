<script setup lang="ts">
import type { TvAsk } from '~/api/types'
import { ApiFailure, api } from '~/api/client'
import { firstName, host } from '~/utils/text'

const hub = useHub()
const room = useRoom()
const { t } = useI18n()
const { act, busy } = useAct()
const words = useErrorText()
useHead({ title: () => t('tv.enter') })

const digits = ref('')
const step = ref<'enter' | 'check' | 'ask' | 'ok'>('enter')
const fault = ref('')
const tv = shallowRef<TvAsk | null>(null)
const input = useTemplateRef<HTMLInputElement>('input')
const still = computed(() => room.home?.resume.find(x => x.stillUrl)?.stillUrl)

function type(e: Event) {
  const el = e.target as HTMLInputElement
  digits.value = el.value = el.value.replace(/\D/g, '').slice(0, 6)
  fault.value = ''
  if (digits.value.length === 6) void check()
}
async function check() {
  step.value = 'check'
  try { tv.value = await api.get<TvAsk>(`/tv/pair/${digits.value}`); step.value = 'ask' }
  catch (e) { fault.value = e instanceof ApiFailure && [400, 404].includes(e.status) ? t('tv.bad') : words(e); step.value = 'enter'; await nextTick(); input.value?.select() }
}
async function answer(approve: boolean) {
  const done = await act(async () => { await api.post(`/tv/pair/${digits.value}`, { approve }); return true })
  if (!done) return again()
  if (approve) step.value = 'ok'
  else { useUi().say(t('tv.denied')); again() }
}
async function again() { digits.value = ''; step.value = 'enter'; tv.value = null; await nextTick(); input.value?.focus() }
onMounted(() => {
  const given = useRoute().query.code
  if (typeof given === 'string' && /^\d{6}$/.test(given)) { digits.value = given; void check() }
  else input.value?.focus({ preventScroll: true })
})
</script>
<template>
  <main class="tvpage">
    <div class="tv" aria-hidden="true"><div class="tv__screen">
      <div v-if="step === 'ok'" key="ok" class="tv__in"><img v-if="still" :src="still" alt=""><div class="tv__hi"><Face :of="hub.me!" :size="56" /><b>{{ $t('home.hello', { name: firstName(hub.me!.name) }) }}</b></div></div>
      <div v-else key="code" class="tv__in"><Mark /><span>{{ $t('tv.on', { host: host(hub.boot!.url) }) }}</span><b class="tn">{{ digits.padEnd(6, '•').replace(/(...)/, '$1 ') }}</b></div>
    </div><i class="tv__foot" /></div>
    <div class="tvform">
      <template v-if="step === 'ok'"><h1>{{ $t('tv.done') }}</h1><p class="lead">{{ $t('tv.doneLead', { name: tv!.deviceName }) }}</p>
        <ul class="ticks"><li v-for="s in tv!.services" :key="s.id"><AppIcon :kind="s.kind" :size="36" /><b>{{ s.title }}</b><span><Ic n="ph:check" /></span></li></ul>
        <div class="btns"><NuxtLink class="btn btn--main" to="/">{{ $t('c.done') }}</NuxtLink><button class="btn" @click="again">{{ $t('tv.more') }}</button></div></template>
      <template v-else-if="step === 'ask'"><h1>{{ $t('tv.ask', { name: tv!.deviceName }) }}</h1><p class="lead">{{ $t(tv!.services.length ? 'tv.askLead' : 'tv.askEmpty') }}</p>
        <ul v-if="tv!.services.length" class="ticks"><li v-for="s in tv!.services" :key="s.id"><AppIcon :kind="s.kind" :size="36" /><b>{{ s.title }}</b></li></ul>
        <p class="hint"><Dots :of="[tv!.platform, tv!.ipHint && $t('tv.from', { ip: tv!.ipHint })]" /></p>
        <div class="btns"><button class="btn btn--main" :disabled="busy" @click="answer(true)">{{ $t('tv.yes') }}</button><button class="btn" :disabled="busy" @click="answer(false)">{{ $t('tv.no') }}</button></div></template>
      <template v-else><h1>{{ $t('tv.title') }}</h1><p class="lead">{{ $t('tv.lead') }}</p>
        <label class="code" :data-step="fault ? 'bad' : step"><input ref="input" inputmode="numeric" autocomplete="one-time-code" maxlength="7" :aria-label="$t('tv.field')" :value="digits" @input="type">
          <span v-for="i in 6" :key="i" class="tn" :data-cur="step === 'enter' && i - 1 === digits.length">{{ digits[i - 1] }}</span></label>
        <p class="hint" role="status" :data-bad="!!fault">{{ fault || $t(step === 'check' ? 'tv.check' : 'tv.life') }}</p></template>
    </div>
  </main>
</template>
