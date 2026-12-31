<script setup lang="ts">
definePageMeta({ layout: 'bare' })
const route = useRoute()
const hub = useHub()
const { t } = useI18n()
useHead({ title: () => t('setup.title') })
const given = typeof route.query.code === 'string' ? route.query.code : ''
const code = ref(given)
const home = ref('')
const error = typeof route.query.error === 'string' ? route.query.error : undefined
</script>
<template>
  <Entrance>
    <p class="login__step">{{ $t('first.step', { n: 1, of: 3 }) }}</p>
    <h1>{{ $t('setup.title') }}</h1>
    <p>{{ $t('setup.lead') }}</p>
    <JoinForm :ticket="{ setup: { code: code.trim() || undefined, home: home.trim() || undefined } }" :error="error">
      <Field v-if="hub.boot?.setupCode && !given" v-model="code" :label="$t('setup.code')" :hint="$t('setup.codeHint')" autocomplete="off" required />
      <Field v-model="home" :label="$t('setup.home')" :placeholder="$t('setup.homeHint')" maxlength="40" autocomplete="off" />
    </JoinForm>
  </Entrance>
</template>
