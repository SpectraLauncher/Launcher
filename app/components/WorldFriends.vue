<template>
  <div class="flex min-h-10 items-center gap-3 rounded-xl border border-default px-4 py-2 text-[13px]">
    <UIcon name="i-lucide-users" class="size-4 shrink-0 text-muted" />
    <p class="min-w-0 flex-1 text-muted">{{ $t(openId ? 'friendWorld.isOpen' : 'friendWorld.howTo') }}</p>
    <UButton v-if="openId" icon="i-lucide-user-plus" size="sm" color="neutral" variant="soft" :label="$t('friendWorld.inviteFriends')" @click="() => { world.inviting.value = openId! }" />
  </div>
</template>

<script setup lang="ts">
/** Without an instance: whichever world is open. */
const props = defineProps<{ instanceId?: string }>()
const world = useFriendWorld()
const openId = computed(() => Object.keys(world.open.value).find(id => !props.instanceId || id === props.instanceId))
</script>
