<script setup lang="ts">
const columns = [{
  label: 'Yadda',
  children: [
    { label: 'Features', to: '/features' },
    { label: 'Download', to: '/download' },
    THEME_BUILDER_LINK,
    { label: 'Changelog', to: '/changelog' }
  ]
}, {
  label: 'Help',
  children: [
    { label: 'Docs', to: '/docs' },
    { label: 'Troubleshooting', to: '/docs#troubleshooting' },
    { label: 'Report a problem', to: `${GITHUB_URL}/issues`, target: '_blank' }
  ]
}, {
  label: 'Project',
  children: [
    { label: 'About', to: '/about' },
    { label: 'Source code', to: GITHUB_URL, target: '_blank' }
  ]
}]
</script>

<template>
  <UFooter :ui="{ root: 'dark bg-contrast text-default', top: 'py-12 lg:py-14', container: 'hidden' }">
    <template #top>
      <UContainer>
        <UFooterColumns :columns="columns">
          <template #left>
            <AppLogo class="h-8 w-auto" />
            <p class="mt-4 text-sm text-muted">
              Free and open source, for Windows
            </p>
          </template>
        </UFooterColumns>
      </UContainer>
    </template>
  </UFooter>
</template>
