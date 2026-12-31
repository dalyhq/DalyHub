<script setup lang="ts">
import type { ApiFailure } from '~/api/client'

/** Данные не пришли: что случилось и кнопка «Ещё раз» */
defineProps<{ of: ApiFailure }>()
defineEmits<{ again: [] }>()
const words = useErrorText()
</script>
<template>
  <div class="blank" role="alert"><p>{{ words(of) }}</p><button class="btn btn--s" @click="$emit('again')">{{ $t('c.again') }}</button></div>
</template>
