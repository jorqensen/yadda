<script setup lang="ts">
useSeoMeta({ title: 'Changelog', description: 'What’s new in Yadda.' })
</script>

<template>
  <div>
    <PageHero
      title="Changelog"
      description="What’s new in each version."
    />
    <UContainer class="py-16 sm:py-20">
      <UChangelogVersions :indicator="false">
        <UChangelogVersion
          title="0.1.0"
          description="The first release. Search and insert snippets with a hotkey, with forms, automatic and conditional text, several languages, folders, backups, themes and support for AI apps."
          :indicator="false"
          :ui="{ container: 'mx-0', title: 'text-2xl' }"
        />
      </UChangelogVersions>
    </UContainer>
  </div>
</template>
