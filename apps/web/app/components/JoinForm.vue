<script setup lang="ts">
import type { Join } from '~/api/types'
import { ApiFailure, api } from '~/api/client'
import { suggestHandle } from '~/utils/text'

/** Новый человек: имя, ник и чем он будет входить. По приглашению или первым хозяином */
const props = defineProps<{ ticket: Pick<Join, 'invite' | 'setup'>, error?: string }>()
const { t, locale } = useI18n()
const passkey = usePasskey()
const words = useErrorText()
const name = ref('')
const handle = ref('')
const own = ref(false)
watch(name, (v) => { if (!own.value) handle.value = suggestHandle(v) })
const password = ref('')
const typing = ref(false)
const busy = ref(false)
const fault = ref<{ at: string, text: string } | null>(props.error ? { at: '', text: words(props.error) } : null)
const AT: Record<string, string> = { bad_name: 'name', bad_handle: 'handle', handle_taken: 'handle', weak_password: 'password' }
const who = (): Join => ({ name: name.value.trim(), handle: handle.value.trim(), lang: locale.value, ...props.ticket })
async function join(how: 'key' | 'password') {
  fault.value = null
  if (!name.value.trim()) { fault.value = { at: 'name', text: t('err.bad_name') }; return }
  if (how === 'password' && !typing.value) { typing.value = true; return }
  busy.value = true
  try {
    if (how === 'key') await passkey.join(who())
    else await api.post('/auth/register', { ...who(), password: password.value })
    // Целиком: Хаб встречает человека на его языке и с его сервисами
    location.href = props.ticket.setup ? '/welcome' : '/'
  }
  catch (e) {
    if (!(e instanceof Dismissed)) fault.value = { at: e instanceof ApiFailure ? AT[e.code] ?? '' : '', text: words(e) }
    busy.value = false
  }
}
const at = (field: string) => (fault.value?.at === field ? fault.value.text : null)
</script>
<template>
  <form class="login__form" @submit.prevent="join(typing || !passkey.ready.value ? 'password' : 'key')">
    <slot />
    <Field v-model="name" :label="$t('join.name')" :error="at('name')" autocomplete="name" maxlength="60" required />
    <Field v-model="handle" :label="$t('join.handle')" :error="at('handle')" autocomplete="username" autocapitalize="none" spellcheck="false" maxlength="32" required @input="own = true" />
    <Field v-if="typing || !passkey.ready.value" v-model="password" :label="$t('join.password')" :hint="$t('join.passwordHint')" :error="at('password')" type="password" autocomplete="new-password" minlength="8" maxlength="200" required />
    <p v-if="fault && !fault.at" class="alert" role="alert"><Ic n="ph:warning-fill" /><span>{{ fault.text }}</span></p>
    <button class="btn btn--main btn--wide" :disabled="busy"><Ic v-if="!typing && passkey.ready.value" n="ph:fingerprint" /><span>{{ $t(typing || !passkey.ready.value ? 'join.enter' : 'join.key') }}</span></button>
    <button v-if="passkey.ready.value" type="button" class="link" @click="typing = !typing">{{ $t(typing ? 'join.byKey' : 'join.byPassword') }}</button>
    <Providers :query="{ invite: ticket.invite, setup: ticket.setup ? ticket.setup.code || '1' : undefined, home: ticket.setup?.home }" />
  </form>
</template>
