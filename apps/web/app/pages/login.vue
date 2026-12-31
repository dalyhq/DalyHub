<script setup lang="ts">
import { api } from '~/api/client'

definePageMeta({ layout: 'bare' })
const route = useRoute()
const { t } = useI18n()
const hub = useHub()
const passkey = usePasskey()
const words = useErrorText()
useHead({ title: () => t('login.title') })

const str = (v: unknown) => (typeof v === 'string' ? v : undefined)
const request = str(route.query.request)
const next = str(route.query.next)
/** Какое приложение ждёт за дверью */
const app = ref<string | null>(null)
if (request) api.get<{ app: string }>(`/oauth/requests/${request}`).then((r) => { app.value = r.app }, () => {})
const step = ref<'start' | 'password'>(passkey.ready.value ? 'start' : 'password')
const login = ref('')
const password = ref('')
const busy = ref(false)
const fault = ref(str(route.query.error) ? words(str(route.query.error)) : '')

async function enter(run: () => Promise<unknown>) {
  busy.value = true
  fault.value = ''
  try {
    await run()
    // Только путь внутри Хаба: чужой адрес в ссылке увёл бы человека после входа
    location.href = request ? `/oauth/continue/${encodeURIComponent(request)}` : next && /^\/(?![/\\])/.test(next) ? next : '/'
  }
  catch (e) {
    if (!(e instanceof Dismissed)) fault.value = words(e)
    busy.value = false
  }
}
</script>
<template>
  <Entrance v-slot="{ home }">
    <h1>{{ app ? $t('login.to', { app }) : home }}</h1>
    <p>{{ $t('login.lead') }}</p>
    <p v-if="fault" class="alert" role="alert"><Ic n="ph:warning-fill" /><span>{{ fault }}</span></p>
    <form v-if="step === 'password'" class="login__form" @submit.prevent="enter(() => api.post('/auth/login', { login, password }))">
      <input v-model="login" class="field" autocomplete="username" autocapitalize="none" spellcheck="false" :placeholder="$t('login.who')" :aria-label="$t('login.who')" required>
      <input v-model="password" class="field" type="password" autocomplete="current-password" :placeholder="$t('login.password')" :aria-label="$t('login.password')" required>
      <button class="btn btn--main btn--wide" :disabled="busy">{{ $t('login.enter') }}</button>
    </form>
    <template v-else>
      <button class="btn btn--main btn--wide" :disabled="busy" @click="enter(passkey.login)"><Ic n="ph:fingerprint" /><span>{{ $t(busy ? 'login.keyWait' : 'login.key') }}</span></button>
    </template>
    <Providers :query="{ request, next }" />
    <button v-if="step === 'start'" class="btn btn--wide" @click="step = 'password'">{{ $t('login.byPassword') }}</button>
    <button v-if="step === 'password' && passkey.ready.value" class="link" @click="step = 'start'">{{ $t('login.other') }}</button>
    <p v-if="!hub.boot?.openRegistration" class="foot">{{ $t('login.closed') }}</p>
    <NuxtLink v-else class="link" to="/i/new">{{ $t('login.new') }}</NuxtLink>
  </Entrance>
</template>
