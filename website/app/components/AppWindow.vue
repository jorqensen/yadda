<!-- A Windows window. Its buttons are only for show. -->
<script setup lang="ts">
defineProps<{ title: string }>()
</script>

<template>
  <div class="flex flex-col rounded-lg bg-panel ring ring-default shadow-panel overflow-hidden">
    <div class="flex items-center justify-between h-9 shrink-0 ps-4 bg-muted text-xs text-muted">
      <span class="truncate">{{ title }}</span>
      <span
        aria-hidden="true"
        class="flex shrink-0"
      >
        <UIcon
          v-for="icon in ['i-lucide-minus', 'i-lucide-square', 'i-lucide-x']"
          :key="icon"
          :name="icon"
          class="size-3 mx-3.5"
        />
      </span>
    </div>
    <slot />
  </div>
</template>
