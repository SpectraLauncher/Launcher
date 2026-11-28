<template>
  <span class="relative block shrink-0" :style="{ width: `${size}px`, height: `${size}px` }">
    <img v-if="person?.image" :src="person.image" alt="" draggable="false" class="size-full rounded-full object-cover">
    <span
      v-else
      class="flex size-full items-center justify-center rounded-full font-semibold text-white"
      :style="{ background: `hsl(${initial.hue} 55% 30%)`, fontSize: `${Math.round(size * 0.4)}px` }"
    >{{ initial.letter }}</span>
    <span
      v-if="status"
      class="absolute rounded-full"
      :class="size >= 56 ? 'right-0.5 bottom-0.5 size-3.5' : size >= 32 ? '-right-0.5 -bottom-0.5 size-3' : '-right-0.5 -bottom-0.5 size-2.5'"
      :style="{ background: SPECTRA_STATUS_COLOUR[status] ?? SPECTRA_STATUS_COLOUR.offline, boxShadow: `0 0 0 ${size >= 32 ? 3 : 2}px ${ring}` }"
    />
  </span>
</template>

<script setup lang="ts">
import type { FriendStatus } from '~/composables/useSpectraAccount'

const props = withDefaults(defineProps<{
  person: { name: string | null, username: string | null, image: string | null } | null
  size?: number
  status?: FriendStatus
  /** The surface behind, so the dot reads as cut out of the avatar. */
  ring?: string
}>(), { size: 36, status: undefined, ring: 'var(--ui-bg-muted)' })

const initial = computed(() => spectraInitial(props.person?.username || props.person?.name))
</script>
