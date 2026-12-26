<script setup lang="ts">
useSeoMeta({ title: 'Changelog', description: 'What’s new in Yadda.' })
</script>

<template>
  <UContainer class="pb-24">
    <UPageHeader
      title="Changelog"
      description="What’s new in each version."
    />
    <UChangelogVersions :indicator="false">
      <UChangelogVersion
        title="0.1.0"
        description="The first release. Its changes are listed here when it’s out."
        :badge="{ label: 'Not released yet', color: 'neutral', variant: 'outline' }"
        :indicator="false"
        :ui="{ container: 'mx-0', title: 'text-2xl' }"
      />
    </UChangelogVersions>
  </UContainer>
</template>
