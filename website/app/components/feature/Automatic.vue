<script setup lang="ts">
const DAYS = { '7 days': 7, '14 days': 14, '30 days': 30 }
const due = ref('14 days')
// The page is built long before it's read, so today is filled in by the browser.
const today = ref(new Date(2026, 2, 14))
onMounted(() => {
  today.value = new Date()
})

function write(date: Date) {
  return date.toLocaleDateString('en-GB', { day: 'numeric', month: 'long' })
}

const dueDate = computed(() => {
  const date = new Date(today.value)
  date.setDate(date.getDate() + DAYS[due.value as keyof typeof DAYS])
  return write(date)
})
</script>

<template>
  <div class="grid gap-4">
    <p class="rounded-xl bg-panel ring ring-default shadow-panel px-6 py-8 sm:px-8 sm:py-10 text-xl/10">
      Sent on <mark class="whitespace-nowrap rounded-md bg-yadda text-ink px-2 py-0.5">{{ write(today) }}</mark>. Please pay by <mark class="whitespace-nowrap rounded-md bg-yadda text-ink px-2 py-0.5">{{ dueDate }}</mark>.
    </p>
    <OptionPicker
      v-model="due"
      label="When it’s due"
      :options="Object.keys(DAYS)"
    />
  </div>
</template>
