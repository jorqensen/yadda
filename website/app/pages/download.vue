<script setup lang="ts">
useSeoMeta({ title: 'Download', description: 'Get Yadda for Windows.' })
</script>

<template>
  <div>
    <PageHero
      title="Download"
      description="The first release isn’t out yet. The installer will be here when it is."
    />
    <UContainer class="py-16 sm:py-20">
      <dl class="max-w-3xl rounded-xl bg-panel px-6 sm:px-8 shadow-panel ring ring-default divide-y divide-default">
        <div class="grid sm:grid-cols-[12rem_1fr] gap-x-8 gap-y-1 py-6">
          <dt class="font-semibold">
            Works on
          </dt>
          <dd class="text-muted">
            Windows 10 and 11, 64-bit
          </dd>
        </div>
        <div class="grid sm:grid-cols-[12rem_1fr] gap-x-8 gap-y-1 py-6">
          <dt class="font-semibold">
            Installer
          </dt>
          <dd class="text-muted">
            The easiest way for most people
          </dd>
        </div>
        <div class="grid sm:grid-cols-[12rem_1fr] gap-x-8 gap-y-1 py-6">
          <dt class="font-semibold">
            Portable
          </dt>
          <dd class="text-muted">
            A zip that keeps its snippets in its own folder, for a USB stick or a locked-down PC
          </dd>
        </div>
      </dl>
      <UButton
        :to="GITHUB_URL"
        target="_blank"
        label="Follow along on GitHub"
        icon="i-simple-icons-github"
        size="xl"
        class="mt-10"
      />
    </UContainer>
  </div>
</template>
