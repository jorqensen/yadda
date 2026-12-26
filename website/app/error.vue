<script setup lang="ts">
import type { NuxtError } from '#app'

defineProps<{ error: NuxtError }>()
</script>

<template>
  <UApp>
    <NuxtLayout>
      <UError
        :error="error"
        :clear="{ label: 'Go to the front page', color: 'primary', size: 'lg' }"
        :ui="{ statusCode: 'headline text-7xl text-highlighted' }"
      />
    </NuxtLayout>
  </UApp>
</template>
