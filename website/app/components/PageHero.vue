<script setup lang="ts">
defineProps<{ title: string, description: string }>()
</script>

<template>
  <div class="light bg-yadda text-ink">
    <UContainer>
      <UPageHeader
        :title="title"
        :description="description"
      />
    </UContainer>
  </div>
</template>
