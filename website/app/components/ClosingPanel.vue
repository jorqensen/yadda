<!-- The last call to download, above rows of text people write all the time. The rows slide as the page scrolls. -->
<script setup lang="ts">
const rows = [
  ['Thanks for your order!', 'Best regards', 'Let me know if you have any questions', 'Our opening hours', 'I’ll get back to you today', 'See the attached file', 'Happy birthday!'],
  ['Sorry for the late reply', '20 Example Street', 'Could you send me your order number?', 'Have a nice weekend', 'Your booking is confirmed', 'Thanks in advance', 'Talk soon']
]
const DISTANCE = 200

const panel = useTemplateRef('panel')
const reducedMotion = useReducedMotion()
const { scrollYProgress } = useScroll({ target: panel, offset: ['start end', 'end start'] })
const left = useTransform(scrollYProgress, progress => reducedMotion.value ? 0 : -DISTANCE * progress)
const right = useTransform(scrollYProgress, progress => reducedMotion.value ? 0 : DISTANCE * (progress - 1))
</script>

<template>
  <section
    ref="panel"
    class="light overflow-hidden rounded-3xl bg-yadda text-ink pt-12 pb-8 sm:pt-16 sm:pb-10"
  >
    <div class="flex flex-col items-center px-5 text-center">
      <h2 class="headline text-3xl sm:text-5xl">
        Stop typing it again
      </h2>
      <p class="mt-4 text-lg">
        Free, for Windows 10 and 11.
      </p>
      <UButton
        to="/download"
        label="Download for Windows"
        icon="i-lucide-download"
        color="neutral"
        size="xl"
        class="mt-6"
      />
    </div>
    <div
      aria-hidden="true"
      class="mt-10 sm:mt-14 grid gap-3"
    >
      <Motion
        v-for="(row, index) in rows"
        :key="index"
        :style="{ x: index ? right : left }"
        class="flex w-max gap-3"
      >
        <!-- Twice, so a row is always wider than the panel. -->
        <span
          v-for="(text, at) in [...row, ...row]"
          :key="at"
          class="rounded-lg bg-ink/8 px-4 py-2 whitespace-nowrap"
        >{{ text }}</span>
      </Motion>
    </div>
  </section>
</template>
