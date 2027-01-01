<script setup lang="ts">
useSeoMeta({ title: 'About', description: 'Yadda is a free snippet manager for Windows, made by one developer and built primarily with AI.' })
</script>

<template>
  <div>
    <PageHero
      title="About"
      description="Who makes Yadda, and how."
    />
    <UContainer class="pt-10 pb-20 sm:pt-12 sm:pb-28">
      <div class="guide">
        <p>
          Yadda is a free snippet manager for Windows, made by one developer. The source code is open under the GPL license, and you can read all of it on <a
            :href="GITHUB_URL"
            target="_blank"
          >GitHub</a>.
        </p>
        <h2>Built with AI</h2>
        <p>
          Yadda is built primarily with AI: most of the code, and much of this site, is written by Claude from Anthropic. The author decides what Yadda should do and how it should work, and tests and verifies it before each release.
        </p>
        <p>
          This is about how Yadda is made. The app itself has no AI in it, and your snippets aren’t sent to one unless you <NuxtLink to="/docs#mcp">connect an AI app</NuxtLink> yourself.
        </p>
        <h2>Found a problem?</h2>
        <p>
          Report it on <a
            :href="`${GITHUB_URL}/issues`"
            target="_blank"
          >GitHub</a>. The <NuxtLink to="/docs#troubleshooting">docs</NuxtLink> have answers to the most common ones.
        </p>
      </div>
    </UContainer>
  </div>
</template>
