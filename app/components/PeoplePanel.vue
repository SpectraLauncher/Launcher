<template>
  <Transition
    enter-active-class="transition-opacity duration-200 ease-out"
    enter-from-class="opacity-0"
    leave-active-class="transition-opacity duration-150 ease-out"
    leave-to-class="opacity-0"
  >
    <div v-if="view" class="absolute inset-0 z-20 bg-black/60" aria-hidden="true" />
  </Transition>
  <Transition
    enter-active-class="transition duration-[240ms] ease-[cubic-bezier(0.22,1,0.36,1)]"
    enter-from-class="translate-x-[calc(100%+0.75rem)] motion-reduce:translate-x-0 motion-reduce:opacity-0"
    leave-active-class="transition duration-150 ease-in"
    leave-to-class="translate-x-[calc(100%+0.75rem)] motion-reduce:translate-x-0 motion-reduce:opacity-0"
  >
    <aside
      v-if="view"
      ref="panelEl"
      role="dialog"
      tabindex="-1"
      :aria-label="title"
      class="absolute inset-y-3 right-3 z-20 flex w-[380px] flex-col overflow-hidden rounded-2xl border border-default bg-muted shadow-[0_24px_64px_rgba(0,0,0,0.5)] outline-none"
    >
      <ChatPane
        v-if="target"
        :key="`${target.kind}:${target.id}`"
        :target="target"
        @back="panel.open({ kind: 'chats' })"
        @popout="popOut(target)"
        @close="panel.close()"
      />
      <template v-else>
        <div class="flex shrink-0 items-center gap-2 border-b border-default py-3 pr-3 pl-5" :class="{ 'border-b-0 pb-0': view.kind === 'chats' }">
          <ChatHome v-if="view.kind === 'chats'" ring="var(--ui-bg-muted)" />
          <template v-else>
            <UButton v-if="view.kind === 'newGroup' || (view.kind === 'add' && chats.available.value)" icon="i-lucide-arrow-left" color="neutral" variant="ghost" size="sm" square class="-ml-2" :aria-label="$t('chat.back')" :title="$t('chat.back')" @click="panel.open({ kind: 'chats' })" />
            <h2 class="min-w-0 flex-1 truncate text-[15px] font-semibold text-highlighted">{{ title }}</h2>
          </template>
          <UButton v-if="view.kind === 'chats'" icon="i-lucide-square-arrow-out-up-right" color="neutral" variant="ghost" size="sm" square :aria-label="$t('chat.openWindow')" :title="$t('chat.openWindow')" @click="popOut()" />
          <UButton icon="i-lucide-x" color="neutral" variant="ghost" size="sm" square :aria-label="$t('common.close')" :title="$t('common.close')" @click="panel.close()" />
        </div>
        <ChatList
          v-if="view.kind === 'chats'"
          @select="t => panel.open(t)"
          @new-group="panel.open({ kind: 'newGroup' })"
          @add-friend="panel.open({ kind: 'add' })"
        />
        <ChatPicker v-else-if="view.kind === 'newGroup'" @done="c => panel.open({ kind: 'group', id: c.id })" @cancel="panel.open({ kind: 'chats' })" />
        <PeopleInbox v-else-if="view.kind === 'inbox'" />
        <PeopleAdd v-else-if="view.kind === 'add'" />
        <PeopleMe v-else-if="view.kind === 'me'" />
        <div v-else-if="view.kind === 'signIn'" class="flex flex-1 flex-col items-center justify-center px-8 pb-16 text-center">
          <UIcon name="i-lucide-users" class="size-10 text-dimmed" />
          <p class="mt-4 text-[15px] font-semibold text-highlighted">{{ $t('spectra.signedOutTitle') }}</p>
          <p class="mt-1.5 max-w-[36ch] text-sm text-muted">{{ $t('spectra.signedOutHint') }}</p>
          <UButton class="mt-5" size="lg" block :label="$t('spectra.signIn')" :loading="signingIn" @click="signIn" />
          <p v-if="signInError" role="alert" class="mt-3 text-[13px] text-error">{{ signInError }}</p>
          <p class="mt-3 text-[13px] text-muted">{{ $t('spectra.browserHint') }}</p>
        </div>
      </template>
    </aside>
  </Transition>
</template>

<script setup lang="ts">
import type { ChatTarget } from '~/composables/useChats'

const { t } = useI18n()
const panel = useAccountPanel()
const account = useSpectraAccount()
const friends = useFriends()
const chats = useChats()

const view = computed(() => panel.view.value)
// Somebody to write to: a friend, or anyone there is already a chat with.
const target = computed<ChatTarget | null>(() => {
  const v = view.value
  if (v?.kind !== 'person' && v?.kind !== 'group') return null
  const known = chats.chatOf(v) || (v.kind === 'person' && friends.friends.value.some(f => f.id === v.id))
  return known ? v : null
})
const title = computed(() => {
  switch (view.value?.kind) {
    case 'chats': return t('chat.title')
    case 'newGroup': return t('chat.newGroup')
    case 'person':
    case 'group': return t('chat.title')
    case 'inbox': return t('spectra.inbox')
    case 'add': return t('spectra.addFriend')
    default: return t('spectra.title')
  }
})

function popOut(to: ChatTarget | null = null) {
  panel.close()
  chats.openWindow(to)
}

// Someone who is no longer a friend, a group you left, or an account that
// signed in or out leaves nothing to show.
watch(target, (now, before) => {
  if (!before || now || (view.value?.kind !== 'person' && view.value?.kind !== 'group')) return
  if (chats.available.value) panel.open({ kind: 'chats' })
  else panel.close()
})
watch([() => account.isSignedIn.value, () => account.hasRail.value], () => panel.close())

const signingIn = ref(false)
const signInError = ref('')
async function signIn() {
  signingIn.value = true
  signInError.value = ''
  try {
    await account.login()
  } catch (e) {
    signInError.value = errorText(e)
  } finally {
    signingIn.value = false
  }
}

// Clicking anywhere else (or pressing Esc) closes the panel. The rail and the
// titlebar button switch it themselves, so clicks there are left to them.
const panelEl = ref<HTMLElement | null>(null)
let opener: HTMLElement | null = null
function onOutsidePointer(e: PointerEvent) {
  const target = e.target as HTMLElement | null
  if (!target || panelEl.value?.contains(target) || target.closest('[data-account-toggle]')) return
  // Dialogs and menus opened from the panel render outside it, in a portal.
  if (target.closest('[role="dialog"], [role="menu"], [data-reka-popper-content-wrapper]')) return
  panel.close()
}
function onKey(e: KeyboardEvent) {
  if (e.key !== 'Escape' || e.defaultPrevented || document.querySelector('[role="menu"], [data-reka-popper-content-wrapper] [role="dialog"]')) return
  panel.close()
}
function listen(on: boolean) {
  const change = on ? 'addEventListener' : 'removeEventListener'
  document[change]('pointerdown', onOutsidePointer as EventListener, true)
  document[change]('keydown', onKey as EventListener)
}
watch(() => panel.isOpen.value, (open) => {
  listen(open)
  // Closed from inside, the focus goes back to the face that opened it.
  if (!open && panelEl.value?.contains(document.activeElement)) opener?.focus({ preventScroll: true })
}, { immediate: true })
watch(view, async (now) => {
  if (!now) return
  const active = document.activeElement as HTMLElement | null
  if (active?.closest('[data-account-toggle]')) opener = active
  await nextTick()
  if (!panelEl.value?.contains(document.activeElement)) panelEl.value?.focus({ preventScroll: true })
}, { flush: 'post' })
onBeforeUnmount(() => listen(false))
</script>
