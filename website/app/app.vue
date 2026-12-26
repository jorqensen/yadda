<script setup lang="ts">
useHead({
  titleTemplate: title => title ? `${title} - Yadda` : 'Yadda: stop typing it again'
})

const description = 'Yadda keeps the text you write over and over. Press a hotkey, search, press Enter, and it’s in the app you were using. Free and open source, for Windows.'

useSeoMeta({
  description,
  ogTitle: 'Yadda',
  ogDescription: description,
  // Needs the full address once the site has a domain.
  ogImage: '/og-image.png',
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
