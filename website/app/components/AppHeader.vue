<script setup lang="ts">
const themeBuilder = { ...THEME_BUILDER_LINK, badge: NEW_BADGE }
// The menu only draws dividers when it's vertical.
const divider = { item: 'relative ms-5 before:absolute before:-start-2.5 before:inset-y-5 before:w-px before:bg-accented' }
</script>

<template>
  <UHeader
    title="Yadda"
    :toggle="{ color: 'neutral' }"
    :ui="{ root: 'bg-default/90 border-b-0', left: 'lg:flex-none', center: 'flex-1 ps-5', right: 'lg:flex-none' }"
  >
    <template #title>
      <AppLogo class="h-6.5 w-auto" />
    </template>

    <UNavigationMenu
      :items="[...NAV_LINKS, { ...themeBuilder, ui: divider }]"
      :ui="{ link: 'text-default' }"
    />

    <template #right>
      <!-- There's no room for it on a narrow screen with large text. -->
      <UColorModeButton class="max-[18rem]:hidden" />
      <UButton
        :to="GITHUB_URL"
        target="_blank"
        icon="i-simple-icons-github"
        aria-label="Yadda on GitHub"
        color="neutral"
        variant="ghost"
        class="hidden sm:inline-flex"
      />
      <UButton
        to="/download"
        label="Download"
        class="sm:ms-1.5"
      />
    </template>

    <template #body>
      <UNavigationMenu
        :items="[[...NAV_LINKS, { label: 'GitHub', to: GITHUB_URL, target: '_blank' }], [themeBuilder]]"
        orientation="vertical"
        :ui="{ link: 'text-base py-2.5' }"
      />
    </template>
  </UHeader>
</template>
