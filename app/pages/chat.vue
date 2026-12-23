<template>
  <div class="flex h-full border-t border-default bg-default">
    <aside class="flex w-72 shrink-0 flex-col border-r border-default bg-muted" :aria-label="$t('chat.title')">
      <template v-if="account.isSignedIn.value">
        <div class="flex shrink-0 items-center py-3 pr-3 pl-5"><ChatHome /></div>
        <ChatList :selected="side ? null : target" @select="pick" @new-group="side = 'group'" @add-friend="side = 'friend'" />
      </template>
    </aside>

    <main class="flex min-w-0 flex-1 flex-col">
      <template v-if="side">
        <header class="flex shrink-0 items-center gap-2 border-b border-default py-3 pr-3 pl-5">
          <h2 class="flex-1 text-[15px] font-semibold text-highlighted">{{ $t(side === 'group' ? 'chat.newGroup' : 'spectra.addFriend') }}</h2>
          <UButton icon="i-lucide-x" color="neutral" variant="ghost" size="sm" square :aria-label="$t('common.close')" :title="$t('common.close')" @click="() => { side = null }" />
        </header>
        <div class="flex min-h-0 w-full max-w-xl flex-1 flex-col">
          <ChatPicker v-if="side === 'group'" @done="c => pick({ kind: 'group', id: c.id })" @cancel="side = null" />
          <PeopleAdd v-else />
        </div>
      </template>
      <ChatPane v-else-if="target" :target="target" in-window />
      <div v-else class="m-auto flex flex-col items-center px-8 text-center">
        <UIcon name="i-lucide-message-circle" class="size-10 text-dimmed" />
        <p class="mt-4 text-[15px] font-semibold text-highlighted">{{ $t(account.isSignedIn.value ? 'chat.pickOne' : 'spectra.signedOutTitle') }}</p>
        <p class="mt-1.5 max-w-[40ch] text-sm text-muted">{{ $t(account.isSignedIn.value ? 'chat.pickOneHint' : 'spectra.signedOutHint') }}</p>
      </div>
    </main>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import type { ChatTarget } from '~/composables/useChats'

definePageMeta({ layout: 'browser' })

const REFRESH_MS = 60_000

const account = useSpectraAccount()
const chats = useChats()
const friends = useFriends()

const target = ref<ChatTarget | null>(null)
const side = ref<'group' | 'friend' | null>(null)
function pick(next: ChatTarget) {
  target.value = next
  side.value = null
}

// Left or removed from the group that is open.
watch(() => target.value?.kind === 'group' && chats.loaded.value && !chats.chatOf(target.value), (gone) => {
  if (gone) target.value = null
})

async function takeTarget() {
  const given = await invoke<ChatTarget | null>('take_chat_target').catch(() => null)
  if (given) pick(given)
}

const instances = useInstancesStore()
// The library may have changed in the main window since the last look.
const refresh = () => {
  if (document.hidden) return
  friends.load()
  instances.load()
}
let timer: ReturnType<typeof setInterval> | null = null
let unlisten: UnlistenFn | null = null
onMounted(async () => {
  timer = setInterval(refresh, REFRESH_MS)
  window.addEventListener('focus', refresh)
  unlisten = await listen('chat://target', takeTarget)
  await takeTarget()
})
onBeforeUnmount(() => {
  if (timer) clearInterval(timer)
  window.removeEventListener('focus', refresh)
  unlisten?.()
})
watch(() => account.user.value?.id, (id, before) => {
  if (before) {
    target.value = null
    friends.clear()
    chats.clear()
  }
  if (!id) return
  friends.load()
  chats.start()
}, { immediate: true })
</script>
