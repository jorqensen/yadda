<script setup lang="ts">
const texts = {
  English: { lang: 'en', text: 'Thank you for your order! We’ll write to you when it’s on its way.' },
  Español: { lang: 'es', text: '¡Gracias por tu pedido! Te escribiremos cuando esté en camino.' },
  Français: { lang: 'fr', text: 'Merci pour votre commande ! Nous vous écrirons dès son expédition.' },
  日本語: { lang: 'ja', text: 'ご注文ありがとうございます。発送しましたらご連絡いたします。' }
}
const language = ref('English')
const current = computed(() => texts[language.value as keyof typeof texts])
</script>

<template>
  <div class="grid gap-4">
    <p
      :lang="current.lang"
      aria-live="polite"
      class="min-h-40 rounded-xl bg-panel ring ring-default shadow-panel px-6 py-8 sm:px-8 text-xl/9"
    >
      <AnimatePresence :initial="false">
        <Motion
          :key="language"
          as="span"
          :initial="{ opacity: 0, y: 8 }"
          :animate="{ opacity: 1, y: 0 }"
          :transition="{ duration: 0.25 }"
          class="block"
        >
          {{ current.text }}
        </Motion>
      </AnimatePresence>
    </p>
    <OptionPicker
      v-model="language"
      label="Language"
      :options="Object.keys(texts)"
    />
  </div>
</template>
