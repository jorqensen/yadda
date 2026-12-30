<template>
  <UFooter :ui="{ root: 'dark bg-contrast text-default py-6' }">
    <template #left>
      <AppLogo class="h-8 w-auto" />
    </template>

    <UNavigationMenu
      :items="[...NAV_LINKS, THEME_BUILDER_LINK, { label: 'Download', to: '/download' }, { label: 'About', to: '/about' }, { label: 'GitHub', to: GITHUB_URL, target: '_blank' }]"
      :external-icon="false"
      :ui="{ root: 'max-w-full', list: 'flex-wrap justify-center' }"
    />

    <template #right>
      <p class="text-sm text-muted">
        Free and open source, for Windows
      </p>
    </template>
  </UFooter>
</template>
