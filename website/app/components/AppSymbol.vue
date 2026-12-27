<!-- branding/kit/logo/yadda-symbol. The lower beak is its own path so the bird can talk. -->
<script setup lang="ts">
defineProps<{ talking?: boolean }>()
</script>

<template>
  <svg
    viewBox="0 0 170 170"
    fill="var(--brand-bird)"
    aria-hidden="true"
    class="overflow-visible"
    xmlns="http://www.w3.org/2000/svg"
  >
    <path
      fill-rule="evenodd"
      d="M80 0V170H40A40 40 0 0 1 0 130V80A80 80 0 0 1 80 0ZM48 83A15 15 0 0 1 33 68A30 30 0 0 1 63 38V46.7A16.5 16.5 0 0 0 48 53A15 15 0 0 1 48 83ZM90 0A80 80 0 0 1 170 80H90Z"
    />
    <path
      :class="{ 'motion-safe:animate-talk': talking }"
      d="M90 90H130A40 40 0 0 1 90 130Z"
    />
  </svg>
</template>
