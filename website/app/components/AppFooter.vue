<template>
  <UFooter :ui="{ root: 'border-t border-default' }">
    <template #left>
      <AppLogo class="h-6 w-auto" />
    </template>

    <UNavigationMenu
      :items="[...NAV_LINKS, { label: 'Download', to: '/download' }, { label: 'GitHub', to: GITHUB_URL, target: '_blank' }]"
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
