<script setup lang="ts">
useSeoMeta({ title: 'Download', description: 'Get Yadda for Windows.' })
</script>

<template>
  <UContainer class="pb-24">
    <UPageHeader
      title="Download"
      description="The first release isn’t out yet. The installer will be here when it is."
    />
    <dl class="max-w-3xl">
      <div class="grid sm:grid-cols-[12rem_1fr] gap-x-8 gap-y-1 py-5 border-t border-default">
        <dt class="font-semibold">
          Works on
        </dt>
        <dd class="text-muted">
          Windows 10 and 11, 64-bit
        </dd>
      </div>
      <div class="grid sm:grid-cols-[12rem_1fr] gap-x-8 gap-y-1 py-5 border-t border-default">
        <dt class="font-semibold">
          Installer
        </dt>
        <dd class="text-muted">
          The easiest way for most people
        </dd>
      </div>
      <div class="grid sm:grid-cols-[12rem_1fr] gap-x-8 gap-y-1 py-5 border-y border-default">
        <dt class="font-semibold">
          Portable
        </dt>
        <dd class="text-muted">
          One file that keeps its snippets next to it, for a USB stick or a locked-down PC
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
</template>
