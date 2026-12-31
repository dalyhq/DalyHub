<script setup lang="ts">
import { api } from '~/api/client'

definePageMeta({ layout: 'bare' })
const { t } = useI18n()
const words = useErrorText()
useHead({ title: () => t('reset.title') })
const path = `/auth/reset/${encodeURIComponent(String((useRoute().params as { token: string }).token))}`
const who = shallowRef<{ name: string, handle: string, avatarUrl: string | null } | null>(null)
const gone = ref(false)
api.get<NonNullable<typeof who.value>>(path).then((r) => { who.value = r }, () => { gone.value = true })
const password = ref('')
const fault = ref('')
const busy = ref(false)
async function save() {
  busy.value = true
  try { await api.post(path, { password: password.value }); location.href = '/' }
  catch (e) { fault.value = words(e); busy.value = false }
}
</script>
<template>
  <Entrance>
    <template v-if="gone"><h1>{{ $t('reset.gone') }}</h1><p>{{ $t('err.bad_link') }}</p><NuxtLink class="btn btn--wide" to="/login">{{ $t('login.enter') }}</NuxtLink></template>
    <template v-else-if="who"><Face :of="who" :size="72" /><h1>{{ $t('reset.title') }}</h1><p>{{ $t('reset.lead', { name: who.name }) }}</p>
      <form class="login__form" @submit.prevent="save"><input type="text" autocomplete="username" :value="who.handle" hidden>
        <Field v-model="password" :label="$t('join.password')" :hint="$t('join.passwordHint')" :error="fault" type="password" autocomplete="new-password" minlength="8" maxlength="200" required />
        <button class="btn btn--main btn--wide" :disabled="busy">{{ $t('reset.save') }}</button></form></template>
  </Entrance>
</template>
