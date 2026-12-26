<template>
  <UHeader
    title="Yadda"
    :toggle="{ color: 'neutral' }"
  >
    <template #title>
      <AppLogo class="h-7 w-auto" />
    </template>

    <UNavigationMenu
      :items="NAV_LINKS"
      :ui="{ link: 'text-ink hover:text-ink hover:before:bg-ink/10 before:bg-transparent data-active:before:bg-ink/10' }"
    />

    <template #right>
      <UColorModeButton class="hover:bg-ink/10" />
      <UButton
        :to="GITHUB_URL"
        target="_blank"
        icon="i-simple-icons-github"
        aria-label="Yadda on GitHub"
        color="neutral"
        variant="ghost"
        class="hidden sm:inline-flex hover:bg-ink/10"
      />
      <UButton
        to="/download"
        label="Download"
        color="neutral"
      />
    </template>

    <template #body>
      <UNavigationMenu
        :items="[...NAV_LINKS, { label: 'GitHub', to: GITHUB_URL, target: '_blank' }]"
        orientation="vertical"
        :ui="{ link: 'text-lg py-2.5' }"
      />
    </template>
  </UHeader>
</template>
