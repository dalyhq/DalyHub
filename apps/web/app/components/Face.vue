<script setup lang="ts">
const props = withDefaults(defineProps<{ of: { name: string, avatarUrl?: string | null }, size?: number }>(), { size: 40 })
const lost = ref(false)
watch(() => props.of.avatarUrl, () => { lost.value = false })
const letters = computed(() => props.of.name.trim().split(/\s+/).slice(0, 2).map(w => [...w][0] ?? '').join('').toUpperCase())
</script>
<template>
  <img v-if="of.avatarUrl && !lost" class="face" :src="of.avatarUrl" :width="size" :height="size" alt="" @error="lost = true">
  <span v-else class="face face--letters" :style="{ width: `${size}px`, height: `${size}px`, fontSize: `${size * .36}px` }" aria-hidden="true">{{ letters }}</span>
</template>
