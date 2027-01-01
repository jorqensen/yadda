<script setup lang="ts">
useSeoMeta({
  description: 'A free, open source snippet manager for Windows. Save the text you write often, and insert it in any app with a hotkey.'
})

useSchemaOrg([
  defineSoftwareApp({
    name: 'Yadda',
    description: 'A snippet manager for Windows.',
    applicationCategory: 'UtilitiesApplication',
    operatingSystem: 'Windows 10, Windows 11',
    url: SITE_URL,
    downloadUrl: `${SITE_URL}/download/`,
    offers: { price: 0, priceCurrency: 'USD' }
  })
])

/** The ones without a section of their own, and how they look. */
const features = ([
  { id: 'automatic', width: 'lg:col-span-7', look: '' },
  { id: 'hotkey', width: 'lg:col-span-5', look: 'dark bg-contrast text-default' },
  { id: 'languages', width: 'lg:col-span-5', look: 'light bg-yadda text-ink' },
  { id: 'mcp', width: 'lg:col-span-7', look: '' }
] as const).map(feature => ({ ...FEATURES.find(({ id }) => id === feature.id)!, ...feature }))
const promises = [{
  title: 'Watch you type',
  description: 'Yadda only reacts to its own hotkey. Everything else you press goes straight to your apps.'
}, {
  title: 'Track you',
  description: 'No usage statistics and no account. It only looks for a new version once a day, and you can turn that off.'
}, {
  title: 'Lock up your snippets',
  description: 'They’re in a plain file on your own PC. Copy it, back it up or move it.'
}, {
  title: 'Lose what you copied',
  description: 'If Yadda needs the clipboard to insert your text, it puts back what was there.'
}]

const questions = [{
  label: 'What does it cost?',
  content: 'Nothing. Yadda is free, and the source code is open for anyone to read or change.'
}, {
  label: 'Does it work in all my apps?',
  content: 'In most of them: email, chat, browsers, documents. The exception is programs you run as administrator, because Windows doesn’t let other apps type into those.'
}, {
  label: 'Which versions of Windows?',
  content: 'Windows 10 and 11, 64-bit. There’s no version for Mac or Linux.'
}, {
  label: 'Do I have to learn any codes?',
  content: 'No. You write a snippet as normal text and add blanks from a menu.'
}]
</script>

<template>
  <UContainer class="pb-16 sm:pb-24">
    <section class="pt-10 sm:pt-16">
      <div class="flex flex-col items-center text-center">
        <h1 class="headline text-[2.5rem] sm:text-6xl">
          <span class="sm:block">The text you write most,</span> <span class="sm:block">ready in any app</span>
        </h1>
        <p class="mt-5 max-w-lg text-lg text-muted text-pretty">
          Yadda is a snippet manager for Windows. Press a hotkey, type a few letters, and your text is in the app you were using.
        </p>
        <UButton
          to="/download"
          label="Download for Windows"
          icon="i-lucide-download"
          color="neutral"
          size="xl"
          class="mt-7"
        />
        <p class="mt-3 text-sm text-muted">
          Free and open source
        </p>
      </div>
      <InsertDemo class="mt-10 sm:mt-12" />
    </section>

    <section class="pt-20 sm:pt-28">
      <h2 class="headline text-3xl sm:text-4xl">
        One snippet for every order
      </h2>
      <p class="mt-3 max-w-xl text-lg text-muted text-pretty">
        Add fields for the parts that change. A small form asks for them and shows the finished text as you type.
      </p>
      <RevealIn class="mt-8">
        <BlanksDemo class="rounded-3xl bg-muted p-4 sm:p-8" />
      </RevealIn>
    </section>

    <section class="pt-20 sm:pt-28">
      <div class="flex flex-wrap items-end justify-between gap-4">
        <h2 class="headline text-3xl sm:text-4xl">
          More it can do
        </h2>
        <UButton
          to="/features"
          label="See all features"
          color="neutral"
          variant="outline"
          size="lg"
        />
      </div>
      <div class="mt-8 grid grid-cols-1 gap-4 sm:gap-5 lg:grid-cols-12">
        <RevealIn
          v-for="(feature, index) in features"
          :key="feature.id"
          :delay="index % 2 * 0.1"
          :class="feature.width"
        >
          <UPageCard
            variant="soft"
            :description="feature.summary"
            class="h-full"
            :class="feature.look"
            :ui="{ description: 'text-default' }"
          >
            <template #title>
              <h3 class="headline text-2xl">
                {{ feature.title }}
              </h3>
            </template>
            <FeatureDemo :id="feature.id" />
          </UPageCard>
        </RevealIn>
      </div>
    </section>

    <section class="pt-20 sm:pt-28">
      <div class="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h2 class="headline text-3xl sm:text-4xl">
            Make it look like yours
          </h2>
          <p class="mt-3 max-w-xl text-lg text-muted text-pretty">
            Yadda comes with light and dark themes, and you can make your own. These are examples to start from.
          </p>
        </div>
        <UButton
          to="/theme-builder"
          label="Open the theme builder"
          color="neutral"
          variant="outline"
          size="lg"
        />
      </div>
      <RevealIn class="mt-8">
        <ThemeShowcase />
      </RevealIn>
    </section>

    <section class="dark mt-20 sm:mt-28 rounded-3xl bg-contrast text-default px-5 py-10 sm:p-12">
      <h2 class="headline text-3xl sm:text-4xl">
        What Yadda doesn’t do
      </h2>
      <dl class="mt-8 sm:mt-10 grid gap-x-12 gap-y-8 md:grid-cols-2">
        <div
          v-for="(promise, index) in promises"
          :key="promise.title"
        >
          <Motion
            as="dt"
            initial="hidden"
            while-in-view="shown"
            :in-view-options="{ once: true, amount: 1 }"
            class="headline relative w-fit text-xl sm:text-2xl"
          >
            {{ promise.title }}
            <!-- Crosses it out. -->
            <Motion
              as="span"
              data-reveal
              :variants="{ hidden: { scaleX: 0 }, shown: { scaleX: 1 } }"
              :transition="{ duration: 0.45, delay: 0.2 + index * 0.15, ease: 'easeInOut' }"
              class="absolute inset-x-0 top-[54%] h-[0.1em] origin-left bg-yadda"
            />
          </Motion>
          <dd class="mt-2.5 max-w-md text-muted text-pretty">
            {{ promise.description }}
          </dd>
        </div>
      </dl>
    </section>

    <section class="grid gap-x-12 gap-y-4 pt-20 sm:pt-28 lg:grid-cols-[1fr_2fr]">
      <h2 class="headline text-3xl sm:text-4xl lg:pt-3">
        Good to know
      </h2>
      <UAccordion
        :items="questions"
        :unmount-on-hide="false"
        default-value="0"
      />
    </section>

    <RevealIn class="mt-20 sm:mt-28">
      <ClosingPanel />
    </RevealIn>
  </UContainer>
</template>
