<script setup lang="ts">
useSeoMeta({ title: 'Download', description: 'Download Yadda for Windows 10 and 11, free. Choose the installer, or a portable version that keeps everything in one folder.' })

const downloads = [{
  title: 'Installer',
  description: 'The best choice for most people. Updates with a click.',
  file: 'yadda-setup.exe',
  button: 'Download the installer',
  to: INSTALLER_URL,
  class: 'light bg-yadda text-ink lg:col-span-7'
}, {
  title: 'Portable',
  description: 'A zip that keeps its snippets in its own folder, for a USB stick or a locked-down PC.',
  file: 'yadda-portable.zip',
  button: 'Download the zip',
  to: PORTABLE_URL,
  class: 'bg-muted lg:col-span-5'
}]
</script>

<template>
  <div>
    <PageHero
      title="Download Yadda"
      description="Free, for Windows 10 and 11, 64-bit."
    />
    <UContainer class="pt-10 sm:pt-12">
      <div class="grid grid-cols-1 lg:grid-cols-12 gap-4 sm:gap-5">
        <section
          v-for="download in downloads"
          :key="download.title"
          class="flex flex-col items-start rounded-3xl p-6 sm:p-8 lg:min-h-72"
          :class="download.class"
        >
          <h2 class="headline text-2xl sm:text-3xl">
            {{ download.title }}
          </h2>
          <p class="mt-2.5 mb-8 max-w-md text-pretty">
            {{ download.description }}
          </p>
          <UButton
            :to="download.to"
            external
            :label="download.button"
            icon="i-lucide-download"
            size="lg"
            color="neutral"
            class="mt-auto"
          />
          <p class="mt-3 text-sm">
            {{ download.file }}
          </p>
        </section>
      </div>
    </UContainer>
    <UContainer class="py-14 sm:py-20 grid grid-cols-1 lg:grid-cols-12 gap-x-6 gap-y-6">
      <h2 class="headline lg:col-span-5 text-2xl">
        If Windows shows a warning
      </h2>
      <div class="guide lg:col-span-7">
        <p>
          Windows may say that it protected your PC, because it doesn’t know who made Yadda. Choose <b>More info</b>, then <b>Run anyway</b>. <NuxtLink to="/docs#unknown-publisher">Why does it say that?</NuxtLink>
        </p>
        <p>
          See the <NuxtLink to="/docs#install">docs</NuxtLink> for help with installing, and <a
            :href="`${GITHUB_URL}/releases`"
            target="_blank"
          >GitHub</a> for older versions.
        </p>
      </div>
    </UContainer>
  </div>
</template>
