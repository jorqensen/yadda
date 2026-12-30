<template>
  <div>
    <a
      href="#content"
      class="sr-only focus:not-sr-only focus:fixed focus:top-3 focus:left-3 focus:z-100 focus:rounded-md focus:bg-ink focus:px-4 focus:py-2 focus:text-paper"
    >Skip to content</a>
    <AppHeader />
    <UMain
      id="content"
      tabindex="-1"
      class="outline-none"
    >
      <slot />
    </UMain>
    <AppFooter />
  </div>
</template>
