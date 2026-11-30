<template>
  <span class="relative block shrink-0" :style="{ width: `${size}px`, height: `${size}px` }">
    <PersonAvatar v-if="faces.length < 2" :person="faces[0] ?? null" :size="size" />
    <template v-else>
      <PersonAvatar :person="faces[0]!" :size="part" class="!absolute top-0 left-0" />
      <PersonAvatar :person="faces[1]!" :size="part" class="!absolute right-0 bottom-0 rounded-full" :style="{ boxShadow: `0 0 0 2px ${ring}` }" />
    </template>
  </span>
</template>

<script setup lang="ts">
import type { Chat } from '~/composables/useChats'

const props = withDefaults(defineProps<{ chat: Chat, size?: number, ring?: string }>(), { size: 40, ring: 'var(--ui-bg-muted)' })

const chats = useChats()
const part = computed(() => Math.round(props.size * 0.66))
const faces = computed(() => {
  const others = props.chat.members.filter(m => m.id !== chats.me.value)
  return (others.length ? others : props.chat.members).slice(0, 2)
})
</script>
