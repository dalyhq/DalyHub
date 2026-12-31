<script setup lang="ts">
definePageMeta({ layout: 'bare' })
const { t } = useI18n()
useHead({ title: () => t('waiting.title') })
const app = useRoute().query.app
</script>
<template>
  <Entrance><h1>{{ typeof app === 'string' ? $t('waiting.app', { app }) : $t('waiting.title') }}</h1><p>{{ $t('waiting.lead') }}</p><NuxtLink class="btn btn--main btn--wide" to="/">{{ $t('c.home') }}</NuxtLink></Entrance>
</template>
