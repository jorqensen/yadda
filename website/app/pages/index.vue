<script setup lang="ts">
const promises = [{
  title: 'It doesn’t watch you type.',
  description: 'Yadda only reacts to its own hotkey. Everything else you press goes straight to your apps.'
}, {
  title: 'It doesn’t phone home.',
  description: 'No tracking, no usage statistics and no account.'
}, {
  title: 'It doesn’t keep your snippets from you.',
  description: 'They’re in a plain file on your own PC. Copy it, back it up or move it.'
}, {
  title: 'It doesn’t lose what you copied.',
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
      <UContainer class="pt-12 pb-6 sm:pt-20 sm:pb-8">
        <div class="grid lg:grid-cols-[1fr_24rem] gap-x-12 gap-y-6 items-end">
          <h1 class="headline text-[clamp(3.5rem,11vw,8.5rem)] leading-[0.92] tracking-[-0.035em]">
            Stop typing it again.
          </h1>
          <div>
            <p class="text-lg/7 text-pretty">
              Yadda keeps the text you write over and over. Press a hotkey, find it, press Enter, and it’s in the app you were using.
            </p>
            <div class="mt-6 flex flex-wrap items-center gap-x-4 gap-y-3">
              <UButton
                to="/download"
                label="Download for Windows"
                color="neutral"
                size="xl"
              />
              <span class="text-sm">Free. First release coming soon.</span>
            </div>
          </div>
        </div>
      </UContainer>
    </section>

    <!-- Half on the yellow, half on the page. -->
    <section class="relative pt-6 sm:pt-8">
      <div class="absolute inset-x-0 top-0 h-72 bg-yadda" />
      <UContainer class="relative">
        <SearchDemo />
      </UContainer>
    </section>

    <section class="py-20 sm:py-28">
      <UContainer>
        <div class="max-w-2xl mb-10 sm:mb-14">
          <h2 class="headline text-4xl sm:text-6xl">
            Leave blanks for the parts that change
          </h2>
          <p class="mt-5 text-lg text-muted text-pretty">
            A name, a date, a choice from a list. Yadda asks for them in a small form, then inserts the finished text. Try changing one.
          </p>
        </div>
        <BlanksDemo />
      </UContainer>
    </section>

    <section class="dark bg-default text-default py-20 sm:py-28">
      <UContainer>
        <h2 class="headline text-4xl sm:text-6xl">
          What Yadda doesn’t do
        </h2>
        <dl class="mt-12 sm:mt-16">
          <div
            v-for="promise in promises"
            :key="promise.title"
            class="grid md:grid-cols-2 gap-x-12 gap-y-2 py-6 border-t border-default"
          >
            <dt class="text-xl font-semibold">
              {{ promise.title }}
            </dt>
            <dd class="text-lg text-muted text-pretty">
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
      <UContainer class="flex flex-wrap items-end justify-between gap-8">
        <p class="headline text-4xl sm:text-6xl max-w-2xl">
          For everything you’ve already typed.
        </p>
        <UButton
          to="/download"
          label="Download for Windows"
          color="neutral"
          size="xl"
        />
      </UContainer>
    </section>
  </div>
</template>
