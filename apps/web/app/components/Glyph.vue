<script setup lang="ts">
import type { Brand } from '~/utils/kinds'

defineProps<{ of: Brand }>()
</script>
<template>
  <Icon v-if="of === 'site'" name="ph:globe-simple" class="glyph" aria-hidden="true" />
  <svg v-else class="glyph" viewBox="0 0 100 100" fill="currentColor" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <template v-if="of === 'cinema'"><path d="M19 25V75" fill="none" stroke-width="10.5" /><path d="M35 31V69L66 50Z" stroke-width="8" /><circle cx="82" cy="50" r="7.5" stroke="none" /></template>
    <path v-else-if="of === 'wave'" d="M16 31C18.83 37.33 27.33 67.33 33 69C38.67 70.67 44.33 41 50 41C55.67 41 61.33 70.67 67 69C72.67 67.33 81.17 37.33 84 31" fill="none" stroke-width="11.5" />
    <template v-else><path d="M20 56V31A11 11 0 0 1 31 20H54" fill="none" stroke-width="11.5" /><path d="M34 76L55.5 41.5L77 76Z" stroke-width="8" /><circle cx="76.5" cy="25" r="7.5" stroke="none" /></template>
  </svg>
</template>
