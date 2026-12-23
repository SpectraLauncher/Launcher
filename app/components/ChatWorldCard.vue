<template>
  <div class="mt-1 flex max-w-sm items-center gap-3 rounded-xl border border-default bg-elevated/60 p-3">
    <span class="flex size-10 shrink-0 items-center justify-center rounded-lg bg-accented text-highlighted"><UIcon name="i-lucide-globe" class="size-5" /></span>
    <div class="min-w-0 flex-1">
      <p v-if="invite" class="truncate text-sm font-semibold text-highlighted" :title="invite.name">{{ invite.name }}</p>
      <p class="text-[13px] text-muted">{{ $t('friendWorld.message') }}</p>
      <p v-if="error" role="alert" class="text-[13px] wrap-anywhere text-error">{{ error }}</p>
    </div>
    <UButton v-if="invite && !mine" size="sm" color="neutral" variant="soft" class="shrink-0" :label="$t('servers.play')" @click="join" />
  </div>
</template>

<script setup lang="ts">
const props = defineProps<{ link: string, mine: boolean }>()

const world = useFriendWorld()
const panel = useAccountPanel()
const invite = computed(() => readWorldInvite(props.link))
const error = ref('')

async function join() {
  error.value = ''
  try {
    await world.answer(props.link)
    panel.close()
  } catch (e) {
    error.value = errorText(e)
  }
}
</script>
