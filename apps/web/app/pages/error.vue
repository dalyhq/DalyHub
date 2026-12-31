<script setup lang="ts">
definePageMeta({ layout: 'bare' })
const { t } = useI18n()
useHead({ title: () => t('broke.title') })
const given = String(useRoute().query.code ?? '')
const code = ['too_many_requests', 'invalid_client', 'invalid_redirect_uri', 'expired'].includes(given) ? given : 'server_error'
</script>
<template>
  <Entrance><h1>{{ $t(`fail.${code}.title`) }}</h1><p>{{ $t(`fail.${code}.text`) }}</p><NuxtLink class="btn btn--main btn--wide" to="/">{{ $t('c.home') }}</NuxtLink></Entrance>
</template>
