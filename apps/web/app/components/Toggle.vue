<script setup lang="ts">
import { SwitchRoot, SwitchThumb } from 'reka-ui'

const on = defineModel<boolean>({ required: true })
defineProps<{ label: string, disabled?: boolean }>()
</script>
<template>
  <SwitchRoot v-model="on" class="switch" :aria-label="label" :disabled="disabled"><SwitchThumb as="i" /></SwitchRoot>
</template>
