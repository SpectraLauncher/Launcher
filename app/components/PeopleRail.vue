<template>
  <nav class="flex w-16 shrink-0 flex-col items-center gap-1 pt-1 pb-3" :aria-label="$t('spectra.friends')" data-account-toggle>
    <UTooltip :text="$t('spectra.inbox')" :content="{ side: 'left' }">
      <button
        type="button"
        class="relative flex size-10 shrink-0 items-center justify-center rounded-xl transition-colors"
        :class="panel.shows({ kind: 'inbox' }) ? 'bg-primary/15 text-primary' : 'text-muted hover:bg-elevated hover:text-highlighted'"
        :aria-label="unread ? `${$t('spectra.inbox')} (${unread})` : $t('spectra.inbox')"
        :aria-expanded="panel.shows({ kind: 'inbox' })"
        @click="panel.toggle({ kind: 'inbox' })"
      >
        <UIcon name="i-lucide-bell" class="size-5" />
        <span
          v-if="unread"
          class="absolute -top-0.5 -right-0.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-primary px-1 text-[11px] font-semibold tabular-nums text-inverted"
        >{{ count(unread) }}</span>
      </button>
    </UTooltip>

    <UTooltip v-if="chats.available.value" :text="$t('chat.title')" :content="{ side: 'left' }">
      <button
        type="button"
        class="relative flex size-10 shrink-0 items-center justify-center rounded-xl transition-colors"
        :class="panel.shows({ kind: 'chats' }) ? 'bg-primary/15 text-primary' : 'text-muted hover:bg-elevated hover:text-highlighted'"
        :aria-label="chats.unread.value ? `${$t('chat.title')} (${chats.unread.value})` : $t('chat.title')"
        :aria-expanded="panel.shows({ kind: 'chats' })"
        @click="panel.toggle({ kind: 'chats' })"
      >
        <UIcon name="i-lucide-message-circle" class="size-5" />
        <span v-if="chats.unread.value" class="absolute -top-0.5 -right-0.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-primary px-1 text-[11px] font-semibold tabular-nums text-inverted">{{ count(chats.unread.value) }}</span>
      </button>
    </UTooltip>

    <div class="mt-2 h-px w-8 shrink-0 bg-(--ui-border-accented)" />

    <div class="flex min-h-0 w-full flex-col items-center gap-2 overflow-y-auto py-2 [scrollbar-width:none]">
      <UTooltip v-if="failed" :text="$t('spectra.friendsFailed')" :content="{ side: 'left' }">
        <button
          type="button"
          class="flex size-10 shrink-0 items-center justify-center rounded-full bg-elevated text-muted transition-colors hover:text-highlighted"
          :aria-label="$t('spectra.friendsFailed')"
          @click="retry"
        >
          <UIcon :name="account.loading.value ? 'i-lucide-loader-circle' : 'i-lucide-cloud-off'" class="size-4.5" :class="{ 'animate-spin': account.loading.value }" />
        </button>
      </UTooltip>
      <template v-else-if="!friends.loaded.value">
        <div v-for="n in 4" :key="n" class="size-10 shrink-0 animate-pulse rounded-full bg-elevated" />
      </template>
      <template v-if="chats.available.value">
        <UTooltip v-for="c in groupChats" :key="c.id" :text="c.name ?? $t('chat.group')" :content="{ side: 'left' }">
          <button
            type="button"
            class="relative shrink-0 rounded-full outline-offset-3"
            :class="panel.shows({ kind: 'group', id: c.id }) ? RING : ''"
            :aria-label="c.unread ? `${c.name ?? $t('chat.group')} (${c.unread})` : c.name ?? $t('chat.group')"
            :aria-expanded="panel.shows({ kind: 'group', id: c.id })"
            @click="panel.toggle({ kind: 'group', id: c.id })"
          >
            <GroupAvatar :chat="c" ring="var(--mk-chrome)" />
            <span v-if="c.unread" class="absolute -top-0.5 -right-0.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-primary px-1 text-[11px] font-semibold tabular-nums text-inverted">{{ count(c.unread) }}</span>
          </button>
        </UTooltip>
        <div v-if="groupChats.length && friends.friends.value.length" class="my-1.5 h-px w-8 shrink-0 bg-(--ui-border-accented)" />
      </template>
      <template v-for="(group, i) in groups" :key="i">
        <div v-if="i && group.length && groups[0]!.length" class="my-1.5 h-px w-8 shrink-0 bg-(--ui-border-accented)" />
        <UTooltip v-for="f in group" :key="f.id" :text="`${personLabel(f)}, ${$t(`spectra.status.${f.status}`)}`" :content="{ side: 'left' }">
          <button
            type="button"
            class="relative shrink-0 rounded-full outline-offset-3 transition-opacity"
            :class="[
              panel.shows({ kind: 'person', id: f.id }) ? RING : '',
              f.status === 'offline' && !waiting(f.id) && !panel.shows({ kind: 'person', id: f.id }) ? 'opacity-50 hover:opacity-100 focus-visible:opacity-100' : '',
            ]"
            :aria-label="`${personLabel(f)}, ${$t(`spectra.status.${f.status}`)}${waiting(f.id) ? ` (${waiting(f.id)})` : ''}`"
            :aria-expanded="panel.shows({ kind: 'person', id: f.id })"
            @click="panel.toggle({ kind: 'person', id: f.id })"
          >
            <PersonAvatar :person="f" :size="40" :status="f.status" ring="var(--mk-chrome)" />
            <span v-if="waiting(f.id)" class="absolute -top-0.5 -right-0.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-primary px-1 text-[11px] font-semibold tabular-nums text-inverted">{{ count(waiting(f.id)) }}</span>
          </button>
        </UTooltip>
      </template>
    </div>

    <UTooltip v-if="account.isSignedIn.value" :text="$t('spectra.addFriend')" :content="{ side: 'left' }">
      <button
        type="button"
        class="flex size-10 shrink-0 items-center justify-center rounded-full border border-dashed transition-colors"
        :class="panel.shows({ kind: 'add' }) ? 'border-primary text-primary' : 'border-(--ui-border-accented) text-muted hover:border-primary hover:text-primary'"
        :aria-label="$t('spectra.addFriend')"
        :aria-expanded="panel.shows({ kind: 'add' })"
        @click="panel.toggle({ kind: 'add' })"
      >
        <UIcon name="i-lucide-user-plus" class="size-4.5" />
      </button>
    </UTooltip>

    <div class="min-h-3 flex-1" />

    <UTooltip v-if="account.isSignedIn.value" :text="`${account.displayName.value}, ${$t(`spectra.mode.${account.presence.value}`)}`" :content="{ side: 'left' }">
      <button
        type="button"
        class="relative shrink-0 rounded-full outline-offset-3"
        :class="panel.shows({ kind: 'me' }) ? RING : ''"
        :aria-label="`${$t('spectra.title')}: ${account.displayName.value}, ${$t(`spectra.mode.${account.presence.value}`)}`"
        :aria-expanded="panel.shows({ kind: 'me' })"
        @click="panel.toggle({ kind: 'me' })"
      >
        <PersonAvatar :person="account.user.value" :size="40" :status="PRESENCE_STATUS[account.presence.value]" ring="var(--mk-chrome)" />
      </button>
    </UTooltip>
  </nav>
</template>

<script setup lang="ts">
const REFRESH_MS = 60_000
/** Drawn over the face, so the status dot cannot cut into it. */
const RING = "after:pointer-events-none after:absolute after:-inset-[5px] after:rounded-full after:border-2 after:border-primary after:content-['']"

const panel = useAccountPanel()
const account = useSpectraAccount()
const friends = useFriends()
const notifications = useSpectraNotifications()
const chats = useChats()

const unread = computed(() => notifications.unread.value)
const groups = computed(() => [friends.starred.value, friends.others.value])
const groupChats = computed(() => chats.chats.value.filter(c => c.kind === 'group'))
const waiting = (id: string) => chats.chatOf({ kind: 'person', id })?.unread ?? 0
const count = (n: number) => (n > 9 ? '9+' : n)

const failed = computed(() =>
  (!account.isSignedIn.value && !!account.error.value) || (!!friends.error.value && !friends.friends.value.length))
const retry = () => (account.isSignedIn.value ? friends.load() : account.refresh())

// Faces are on screen all the time, so their status has to keep up on its own.
const refresh = () => { if (!document.hidden) friends.load() }
let timer: ReturnType<typeof setInterval> | null = null
onMounted(() => {
  timer = setInterval(refresh, REFRESH_MS)
  window.addEventListener('focus', refresh)
})
onBeforeUnmount(() => {
  if (timer) clearInterval(timer)
  window.removeEventListener('focus', refresh)
})
watch(() => account.user.value?.id, (id) => {
  friends.clear()
  chats.clear()
  if (!id) return
  friends.load()
  chats.start()
  notifications.start()
}, { immediate: true })
// A request or an answer came in.
watch(() => notifications.items.value[0]?.id, refresh)
</script>
