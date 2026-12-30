<script setup lang="ts">
useSeoMeta({ title: 'Download', description: 'Download Yadda for Windows 10 and 11, free. Choose the installer, or a portable version that keeps everything in one folder.' })

const downloads = [{
  title: 'Installer',
  description: 'The best choice for most people. Updates with a click.',
  file: 'yadda-setup.exe',
  to: INSTALLER_URL,
  color: 'primary' as const
}, {
  title: 'Portable',
  description: 'A zip that keeps its snippets in its own folder, for a USB stick or a locked-down PC.',
  file: 'yadda-portable.zip',
  to: PORTABLE_URL,
  color: 'neutral' as const
}]
</script>

<template>
  <div>
    <PageHero
      title="Download"
      description="Free, for Windows 10 and 11, 64-bit."
    />
    <UContainer class="py-16 sm:py-20">
      <div class="grid md:grid-cols-2 gap-6 max-w-4xl">
        <section
          v-for="download in downloads"
          :key="download.title"
          class="flex flex-col items-start rounded-xl bg-panel p-6 sm:p-8 shadow-panel ring ring-default"
        >
          <h2 class="headline text-3xl">
            {{ download.title }}
          </h2>
          <p class="mt-3 mb-6 text-muted text-pretty">
            {{ download.description }}
          </p>
          <UButton
            :to="download.to"
            external
            :label="download.file"
            icon="i-lucide-download"
            size="xl"
            :color="download.color"
            class="mt-auto"
          />
        </section>
      </div>
      <div class="guide mt-12">
        <h2>If Windows shows a warning</h2>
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
