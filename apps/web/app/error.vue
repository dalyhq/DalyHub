<script setup lang="ts">
import type { NuxtError } from '#app'

const props = defineProps<{ error: NuxtError }>()
const missing = computed(() => props.error.status === 404)
</script>
<template>
  <main class="note"><Mark class="login__mark" /><h1>{{ $t(missing ? 'lost.title' : 'broke.title') }}</h1><p class="lead">{{ $t(missing ? 'lost.text' : 'broke.text') }}</p>
    <button class="btn btn--main" @click="clearError({ redirect: '/' })">{{ $t('c.home') }}</button></main>
</template>
