<script setup lang="ts">
defineProps<{ pressed?: boolean }>()
</script>

<template>
  <UKbd
    variant="outline"
    class="h-9 min-w-9 px-2.5 rounded-md bg-paper text-ink text-sm font-semibold ring-2 ring-ink shadow-[0_4px_0_var(--color-ink)] transition-[translate,box-shadow] duration-75"
    :class="{ 'translate-y-1 shadow-none': pressed }"
  >
    <slot />
  </UKbd>
</template>
