<script setup lang="ts">
const hub = useHub()
const { locale } = useI18n()
useHead(() => ({
  htmlAttrs: { 'lang': locale.value, 'data-private': hub.hidden ? '' : undefined },
  titleTemplate: t => (t ? `${t} · ${hub.name}` : hub.name),
}))
// Без связи с Хабом входа не показываем: человек решил бы, что его выгнали
let timer: ReturnType<typeof setTimeout> | undefined
async function again() { clearTimeout(timer); await hub.load(); if (hub.offline) timer = setTimeout(again, 5000); else await navigateTo(useRoute().fullPath, { replace: true }) }
watch(() => hub.offline, (off) => { if (off) timer = setTimeout(again, 5000) }, { immediate: true })
</script>
<template>
  <main v-if="hub.offline" class="note"><Mark class="login__mark" /><h1>{{ $t('off.title') }}</h1><p class="lead">{{ $t('off.text') }}</p><button class="btn btn--main" @click="again">{{ $t('c.again') }}</button></main>
  <NuxtLayout v-else-if="hub.boot"><NuxtPage /></NuxtLayout>
  <Hosts v-if="hub.boot?.me" />
</template>
