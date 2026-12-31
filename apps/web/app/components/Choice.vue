<script setup lang="ts" generic="T extends string | number">
import { RadioGroupItem, RadioGroupRoot } from 'reka-ui'

/** Один из нескольких коротких вариантов */
const value = defineModel<T>({ required: true })
defineProps<{ label: string, of: { id: T, name: string }[] }>()
</script>
<template>
  <RadioGroupRoot class="choice" :aria-label="label" orientation="horizontal" :model-value="String(value)" @update:model-value="v => { const x = of.find(o => String(o.id) === v); if (x) value = x.id }">
    <RadioGroupItem v-for="o in of" :key="o.id" :value="String(o.id)">{{ o.name }}</RadioGroupItem>
  </RadioGroupRoot>
</template>
