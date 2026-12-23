<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <header class="flex shrink-0 items-center gap-3 py-3 pr-3 pl-5" :class="{ 'border-b border-default': !tabs.length }">
      <UButton
        v-if="!inWindow && chats.available.value"
        icon="i-lucide-arrow-left"
        color="neutral"
        variant="ghost"
        size="sm"
        square
        class="-ml-2"
        :aria-label="$t('chat.back')"
        :title="$t('chat.back')"
        @click="emit('back')"
      />
      <GroupAvatar v-if="chat?.kind === 'group'" :chat="chat" :ring="surface" />
      <PersonAvatar v-else :person="person" :size="40" :status="friend?.status" :ring="surface" />
      <div class="min-w-0 flex-1">
        <h2 class="truncate text-[15px] font-semibold text-highlighted">{{ name }}</h2>
        <p class="truncate text-[13px] tabular-nums text-muted">{{ line }}</p>
      </div>
      <div class="flex shrink-0 items-center">
        <UDropdownMenu v-if="menu.length" :items="menu" :content="{ align: 'end' }">
          <UButton icon="i-lucide-ellipsis-vertical" color="neutral" variant="ghost" size="sm" square :aria-label="$t('spectra.more')" :title="$t('spectra.more')" />
        </UDropdownMenu>
        <template v-if="!inWindow">
          <UButton v-if="chats.available.value" icon="i-lucide-square-arrow-out-up-right" color="neutral" variant="ghost" size="sm" square :aria-label="$t('chat.openWindow')" :title="$t('chat.openWindow')" @click="emit('popout')" />
          <UButton icon="i-lucide-x" color="neutral" variant="ghost" size="sm" square :aria-label="$t('common.close')" :title="$t('common.close')" @click="emit('close')" />
        </template>
      </div>
    </header>

    <div v-if="tabs.length" role="tablist" class="flex shrink-0 gap-1 border-b border-default px-3">
      <button
        v-for="key in tabs"
        :key="key"
        type="button"
        role="tab"
        :aria-selected="tab === key"
        class="-mb-px border-b-2 px-2.5 py-2 text-[13px] font-medium transition-colors"
        :class="tab === key ? 'border-primary text-highlighted' : 'border-transparent text-muted hover:text-highlighted'"
        @click="tab = key"
      >
        {{ $t(`chat.pane.${key}`) }}
      </button>
    </div>

    <div v-if="removing" class="shrink-0 border-b border-default px-5 py-4" role="alertdialog" aria-labelledby="remove-question" @keydown.esc.stop="removing = false">
      <p id="remove-question" class="text-sm wrap-anywhere text-toned">{{ $t('spectra.removeConfirm', { name }) }}</p>
      <div class="mt-3 flex flex-wrap gap-2">
        <UButton ref="keep" color="neutral" variant="soft" :label="$t('common.cancel')" @click="() => { removing = false }" />
        <UButton color="error" :label="$t('spectra.removeFriend')" :loading="busy" @click="removeFriend" />
      </div>
    </div>
    <p v-if="error" role="alert" class="shrink-0 px-5 pt-3 text-[13px] text-error">{{ error }}</p>

    <PeoplePacks v-if="tab === 'packs' && friend" :person="friend" />
    <ChatMembers v-else-if="tab === 'people' && chat" :chat="chat" />
    <ChatThread v-else :target="target" :name="name" :writable="writable" />
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import type { ChatTarget } from '~/composables/useChats'

const props = defineProps<{ target: ChatTarget, inWindow?: boolean }>()
const emit = defineEmits<{ back: [], popout: [], close: [] }>()

type Tab = 'chat' | 'packs' | 'people'

const { t } = useI18n()
const account = useSpectraAccount()
const chats = useChats()
const friends = useFriends()

const surface = computed(() => `var(--ui-bg${props.inWindow ? '' : '-muted'})`)
const chat = computed(() => chats.chatOf(props.target))
const friend = computed(() => props.target.kind === 'person' ? friends.friends.value.find(f => f.id === props.target.id) ?? null : null)
// Someone who is no longer a friend is still named by the chat you had.
const person = computed(() => friend.value ?? (chat.value ? chats.peerOf(chat.value) : null))

const name = computed(() => props.target.kind === 'group' ? chat.value?.name ?? t('chat.group') : personLabel(person.value))
const line = computed(() => {
  if (props.target.kind === 'group') {
    const members = chat.value?.members ?? []
    const online = friends.friends.value.filter(f => f.status !== 'offline' && members.some(m => m.id === f.id)).length
    return t('chat.groupLine', { n: members.length, online })
  }
  if (!friend.value) return t('chat.notFriend')
  const { status, mcUsername } = friend.value
  return status === 'in_game' && mcUsername ? t('spectra.playingAs', { name: mcUsername }) : t(`spectra.status.${status}`)
})
const writable = computed(() => props.target.kind === 'group' ? !!chat.value : !!friend.value)

const tabs = computed<Tab[]>(() => {
  if (props.target.kind === 'group') return ['chat', 'people']
  if (props.inWindow || !friend.value) return []
  return chats.available.value ? ['chat', 'packs'] : []
})
const picked = ref<Tab>('chat')
const tab = computed<Tab>({
  // Where the site has no chat, a friend is still the packs you share.
  get: () => !chats.available.value && friend.value ? 'packs' : tabs.value.includes(picked.value) ? picked.value : 'chat',
  set: (value) => { picked.value = value },
})

const busy = ref(false)
const error = ref('')
const removing = ref(false)
const keep = ref<{ $el: HTMLElement } | null>(null)
// After the menu that asked has handed the focus back.
watch(removing, (on) => { if (on) setTimeout(() => keep.value?.$el.focus(), 50) })
watch(() => `${props.target.kind}:${props.target.id}`, () => {
  picked.value = 'chat'
  removing.value = false
  error.value = ''
})

async function run(fn: () => Promise<unknown>) {
  busy.value = true
  error.value = ''
  try {
    await fn()
  } catch (e) {
    error.value = errorText(e)
  } finally {
    busy.value = false
  }
}

const menu = computed(() => {
  const f = friend.value
  if (!f) return []
  const starred = friends.isFavourite(f.id)
  return [[
    ...(f.username ? [{ label: t('spectra.profile'), icon: 'i-lucide-arrow-up-right', onSelect: () => { run(async () => openExternal(await invoke<string>('spectra_profile_url', { username: f.username }))) } }] : []),
    { label: t(starred ? 'spectra.unfavourite' : 'spectra.favourite'), icon: starred ? 'i-lucide-star-off' : 'i-lucide-star', onSelect: () => friends.toggleFavourite(f.id) },
  ], [
    { label: t('spectra.removeFriend'), icon: 'i-lucide-user-minus', onSelect: () => { removing.value = true } },
  ]]
})

const removeFriend = () => run(async () => {
  await account.api('DELETE', `/api/friends/${friend.value!.friendshipId}`)
  removing.value = false
  await Promise.all([friends.load(), chats.load()])
})
</script>
