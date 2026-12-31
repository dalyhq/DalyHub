<script setup lang="ts">
const props = defineProps<{ text: string, code?: boolean }>()
const { copy } = useCopy()
</script>
<template>
  <button type="button" class="copy" :class="{ 'copy--code': code }" :aria-label="`${$t('c.copy')}: ${text}`" @click="copy(props.text)"><b :class="code ? 'tn' : 'cut'">{{ text }}</b><Ic n="ph:copy" /></button>
</template>
