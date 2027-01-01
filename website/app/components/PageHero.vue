<script setup lang="ts">
defineProps<{ title: string, description: string }>()
defineSlots<{ links?: () => unknown }>()
</script>

<template>
  <UContainer>
    <UPageHeader
      :title="title"
      :description="description"
    >
      <template
        v-if="$slots.links"
        #links
      >
        <slot name="links" />
      </template>
    </UPageHeader>
  </UContainer>
</template>
