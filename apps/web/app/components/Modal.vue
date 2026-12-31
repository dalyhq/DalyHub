<script setup lang="ts">
import { DialogClose, DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from 'reka-ui'

const open = defineModel<boolean>({ required: true })
defineProps<{ title: string }>()
</script>
<template>
  <DialogRoot v-model:open="open">
    <DialogPortal>
      <DialogOverlay class="veil">
        <DialogContent class="dialog" :aria-describedby="undefined">
          <DialogTitle as="h2">{{ title }}</DialogTitle>
          <slot />
          <DialogClose class="x" :aria-label="$t('c.close')"><Ic n="ph:x" /></DialogClose>
        </DialogContent>
      </DialogOverlay>
    </DialogPortal>
  </DialogRoot>
</template>
