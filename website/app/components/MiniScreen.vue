<!-- A small screen with a document open, to show where things appear. -->
<template>
  <div class="relative h-72 sm:h-80 rounded-xl bg-accented ring ring-accented overflow-hidden">
    <div
      aria-hidden="true"
      class="absolute inset-x-[12%] top-[10%] bottom-0 rounded-t-lg bg-panel p-6 sm:p-8"
    >
      <div class="grid gap-4 *:h-2 *:rounded-full *:bg-accented">
        <span class="w-1/3" />
        <span class="w-11/12" />
        <span class="w-4/5" />
        <span class="relative w-2/5">
          <!-- The text cursor. -->
          <span class="absolute -right-2 -top-1.5 h-5 w-0.5 bg-primary" />
        </span>
      </div>
    </div>
    <slot />
  </div>
</template>
