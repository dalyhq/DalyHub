<script setup lang="ts">
const props = withDefaults(defineProps<{ kind: string, size?: number }>(), { size: 48 })
const brand = computed(() => brandOf(props.kind))
</script>
<template>
  <span v-if="brand === 'site'" class="ghosticon" :style="{ width: `${size}px`, height: `${size}px` }"><Ic n="ph:globe-simple" /></span>
  <img v-else class="appicon" :src="`/services/${brand}.svg`" :width="size" :height="size" alt="">
</template>
