<script setup lang="ts">
useHead({
  titleTemplate: title => title ? `${title} - Yadda` : 'Yadda: snippet manager for Windows'
})

// The pages have their own titles and descriptions, which Nuxt SEO also uses for shared links.
useSeoMeta({
  ogImage: `${SITE_URL}/og-image.png`,
  ogImageWidth: 1200,
  ogImageHeight: 630,
  ogImageAlt: 'Yadda',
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
