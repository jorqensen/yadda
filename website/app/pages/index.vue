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
  <div>
    <section class="light bg-yadda text-ink">
      <UContainer class="flex flex-col items-center pt-14 pb-14 sm:pt-20 sm:pb-16 text-center">
        <h1 class="headline text-[clamp(2.75rem,7.2vw,5.75rem)] leading-[0.95] tracking-[-0.035em]">
          <span class="sm:block">The text you write most,</span> <span class="sm:block">ready in any app</span>
        </h1>
        <p class="mt-6 sm:mt-8 max-w-xl text-lg/7 sm:text-xl/8 text-pretty">
          Yadda is a snippet manager for Windows. Press a hotkey, type a few letters, and your text is in the app you were using.
        </p>
        <div class="mt-8 flex flex-wrap justify-center gap-3">
          <UButton
            to="/download"
            label="Download for Windows"
            icon="i-lucide-download"
            color="neutral"
            size="xl"
            class="px-5 py-3"
          />
          <UButton
            to="/features"
            label="See the features"
            color="neutral"
            variant="ghost"
            size="xl"
            class="px-5 py-3 ring-2 ring-inset ring-ink hover:bg-ink/10 active:bg-ink/10"
          />
        </div>
        <p class="mt-4 text-sm">
          Free and open source
        </p>
      </UContainer>
    </section>

    <!-- Half on the yellow, half on the page. -->
    <section class="relative">
      <div class="absolute inset-x-0 top-0 h-60 bg-yadda" />
      <UContainer class="relative">
        <SearchDemo class="max-w-5xl mx-auto" />
      </UContainer>
    </section>

    <section class="py-20 sm:py-28">
      <UContainer>
        <div class="flex flex-wrap items-end justify-between gap-x-8 gap-y-4 mb-8 sm:mb-12">
          <h2 class="headline text-4xl sm:text-6xl">
            What it can do
          </h2>
          <UButton
            to="/features"
            label="See all features"
            color="neutral"
            variant="outline"
            size="lg"
          />
        </div>
        <FeatureTour />
      </UContainer>
    </section>

    <section class="dark bg-contrast text-default py-20 sm:py-28">
      <UContainer>
        <h2 class="headline text-4xl sm:text-6xl">
          What Yadda doesn’t do
        </h2>
        <dl class="mt-12 sm:mt-16 grid md:grid-cols-2 gap-x-16 gap-y-12 sm:gap-y-16">
          <div
            v-for="promise in promises"
            :key="promise.title"
          >
            <dt class="headline text-3xl sm:text-[2.5rem] line-through decoration-yadda decoration-[0.08em]">
              {{ promise.title }}
            </dt>
            <dd class="mt-4 max-w-md text-lg text-muted text-pretty">
              {{ promise.description }}
            </dd>
          </div>
        </dl>
      </UContainer>
    </section>

    <section class="py-20 sm:py-28">
      <UContainer class="grid lg:grid-cols-[1fr_1.6fr] gap-x-12 gap-y-8">
        <h2 class="headline text-4xl sm:text-6xl">
          Good to know
        </h2>
        <UAccordion
          :items="questions"
          :unmount-on-hide="false"
          default-value="0"
        />
      </UContainer>
    </section>

    <section class="light bg-yadda text-ink py-16 sm:py-24">
      <UContainer class="flex items-center justify-between gap-12">
        <div>
          <h2 class="headline text-4xl sm:text-6xl">
            Get Yadda
          </h2>
          <p class="mt-4 text-lg">
            For Windows 10 and 11, installed or portable.
          </p>
          <UButton
            to="/download"
            label="Download for Windows"
            color="neutral"
            size="xl"
            class="mt-8"
          />
        </div>
        <AppSymbol class="hidden md:block size-56 lg:size-72 shrink-0" />
      </UContainer>
    </section>
  </div>
</template>
