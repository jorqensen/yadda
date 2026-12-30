<script setup lang="ts">
useHead({
  titleTemplate: title => title ? `${title} - Yadda` : 'Yadda: snippet manager for Windows'
})

const description = 'A snippet manager for Windows. Save the text you write often, and insert it in any app with a hotkey. Free and open source.'

useSeoMeta({
  description,
  ogTitle: 'Yadda',
  ogDescription: description,
  ogImage: `${SITE_URL}/og-image.png`,
  twitterCard: 'summary_large_image'
})
</script>

<template>
  <UApp>
    <NuxtLayout>
      <NuxtPage />
    </NuxtLayout>
  </UApp>
</template>
