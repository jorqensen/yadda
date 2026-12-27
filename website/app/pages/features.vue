<script setup lang="ts">
useSeoMeta({ title: 'Features', description: 'What Yadda does.' })

const features = [{
  id: 'search',
  title: 'Search from anywhere',
  description: 'The hotkey opens a search over whatever you’re working in. Type a few letters, press Enter, and you’re back where you were.'
}, {
  id: 'forms',
  title: 'Forms and input',
  description: 'Text, dates, lists, several choices or a checkbox. A small form asks for what changes from time to time, and shows the finished text as you go.'
}, {
  id: 'automatic',
  title: 'Things that fill themselves in',
  description: 'Today’s date, the time, or whatever you copied last. You can also choose where the cursor ends up.'
}, {
  id: 'languages',
  title: 'More than one language',
  description: 'Keep a snippet in several languages and pick one when you insert it.'
}, {
  id: 'themes',
  title: 'Folders and themes',
  description: 'Sort your snippets into folders, and choose from light and dark themes.'
}, {
  id: 'apps',
  title: 'Your choice of apps',
  description: 'Use the hotkey everywhere, only in some apps, or everywhere except in them.'
}]

const automatic = [
  { label: 'Today’s date', value: '14 March' },
  { label: 'A week from now', value: '21 March' },
  { label: 'The time', value: '14:32' },
  { label: 'What you copied', value: 'Example Street 1' }
]

// Background, text and accent of some of the app's themes.
const themes = [
  { name: 'Yadda', colors: ['#FBF6EE', '#211A14', '#FFC53D'] },
  { name: 'Solarized', colors: ['#FDF6E3', '#3F5259', '#268BD2'] },
  { name: 'Nord', colors: ['#2E3440', '#ECEFF4', '#88C0D0'] },
  { name: 'Dracula', colors: ['#282A36', '#F8F8F2', '#BD93F9'] },
  { name: 'Gruvbox', colors: ['#282828', '#EBDBB2', '#FE8019'] },
  { name: 'Rosé Pine', colors: ['#1F1D2E', '#E0DEF4', '#EBBCBA'] }
]
</script>

<template>
  <div>
    <PageHero
      title="Features"
      description="Small things that save you from typing the same text twice."
    />
    <UContainer class="py-16 sm:py-24 grid gap-16 sm:gap-24">
      <section
        v-for="feature in features"
        :key="feature.id"
        class="grid md:grid-cols-2 gap-x-16 gap-y-8 items-center"
      >
        <div>
          <h2 class="headline text-3xl sm:text-4xl">
            {{ feature.title }}
          </h2>
          <p class="mt-4 max-w-md text-lg text-muted text-pretty">
            {{ feature.description }}
          </p>
        </div>

        <div
          aria-hidden="true"
          class="rounded-xl bg-panel ring ring-default shadow-panel overflow-hidden"
        >
          <template v-if="feature.id === 'search'">
            <p class="flex items-center gap-3 px-5 h-14 border-b border-default">
              <UIcon
                name="i-lucide-search"
                class="size-5 text-muted"
              />
              addr
            </p>
            <div class="p-2">
              <p class="rounded-md bg-yadda text-ink px-3 py-2.5">
                <b>Addr</b>ess, office
              </p>
              <p class="px-3 py-2.5">
                <b>Addr</b>ess, warehouse
              </p>
              <p class="px-3 py-2.5">
                Change of <b>addr</b>ess
              </p>
            </div>
          </template>

          <p
            v-else-if="feature.id === 'forms'"
            class="px-6 py-10 sm:px-8 text-xl/10"
          >
            Hi <span class="rounded-md bg-yadda text-ink px-2 py-0.5">First name</span>, your table for <span class="rounded-md bg-yadda text-ink px-2 py-0.5">Guests</span> is booked on <span class="rounded-md bg-yadda text-ink px-2 py-0.5">Date</span>.
          </p>

          <div
            v-else-if="feature.id === 'automatic'"
            class="px-6 divide-y divide-default"
          >
            <p
              v-for="item in automatic"
              :key="item.label"
              class="flex justify-between gap-4 py-4"
            >
              <span class="text-muted">{{ item.label }}</span>
              <span class="font-semibold">{{ item.value }}</span>
            </p>
          </div>

          <template v-else-if="feature.id === 'languages'">
            <p class="flex items-center px-5 h-14 border-b border-default text-muted">
              Which language?
            </p>
            <div class="p-2">
              <p class="flex justify-between gap-4 rounded-md bg-yadda text-ink px-3 py-2.5">
                English <span class="truncate">Thanks for your order</span>
              </p>
              <p class="flex justify-between gap-4 px-3 py-2.5">
                Dansk <span class="text-muted truncate">Tak for din bestilling</span>
              </p>
              <p class="flex justify-between gap-4 px-3 py-2.5">
                Deutsch <span class="text-muted truncate">Danke für Ihre Bestellung</span>
              </p>
            </div>
          </template>

          <div
            v-else-if="feature.id === 'themes'"
            class="grid grid-cols-2 sm:grid-cols-3 gap-4 p-6"
          >
            <div
              v-for="theme in themes"
              :key="theme.name"
            >
              <div
                class="grid gap-2 rounded-md p-3 ring ring-default"
                :style="{ backgroundColor: theme.colors[0] }"
              >
                <span
                  class="h-4 rounded-sm"
                  :style="{ backgroundColor: theme.colors[2] }"
                />
                <span
                  class="h-1.5 w-4/5 rounded-full"
                  :style="{ backgroundColor: theme.colors[1] }"
                />
                <span
                  class="h-1.5 w-3/5 rounded-full"
                  :style="{ backgroundColor: theme.colors[1] }"
                />
              </div>
              <p class="mt-2 text-sm text-muted">
                {{ theme.name }}
              </p>
            </div>
          </div>

          <div
            v-else
            class="grid gap-4 px-6 py-7"
          >
            <p
              v-for="(choice, index) in ['Everywhere', 'Everywhere except in some apps', 'Only in some apps']"
              :key="choice"
              class="flex items-center gap-3"
            >
              <span
                class="size-5 rounded-full"
                :class="index === 2 ? 'border-6 border-yadda bg-ink' : 'border border-accented'"
              />
              {{ choice }}
            </p>
            <p class="flex flex-wrap gap-2 ps-8 text-sm">
              <span
                v-for="app in ['Outlook', 'Teams', 'Chrome']"
                :key="app"
                class="rounded-md bg-muted px-2.5 py-1"
              >{{ app }}</span>
            </p>
          </div>
        </div>
      </section>
    </UContainer>
  </div>
</template>
