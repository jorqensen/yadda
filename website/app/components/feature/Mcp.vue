<script setup lang="ts">
const search = ref(true)
const add = ref(false)
</script>

<template>
  <div class="grid sm:grid-cols-[1fr_13rem] rounded-xl bg-panel ring ring-default shadow-panel overflow-hidden">
    <div class="flex flex-col gap-4 min-h-72 p-5 sm:p-6">
      <p class="self-end max-w-[85%] rounded-xl rounded-br-sm bg-elevated px-4 py-2.5">
        Save a snippet that thanks people for reporting a bug.
      </p>
      <p
        aria-live="polite"
        class="self-start max-w-[85%] rounded-xl rounded-bl-sm bg-yadda text-ink px-4 py-2.5"
      >
        <template v-if="add">
          {{ search ? 'You didn’t have one yet, so I’ve added “Bug report thanks” to Yadda.' : 'I’ve added “Bug report thanks” to Yadda.' }}
        </template>
        <template v-else>
          I’m not allowed to add snippets. You can change that in Yadda’s settings.
        </template>
      </p>
    </div>
    <div class="flex flex-col gap-4 border-t sm:border-t-0 sm:border-s border-default bg-muted p-5 sm:p-6">
      <p class="font-semibold">
        Tools you allow
      </p>
      <USwitch
        v-model="search"
        label="Search snippets"
      />
      <USwitch
        v-model="add"
        label="Add a snippet"
      />
    </div>
  </div>
</template>
