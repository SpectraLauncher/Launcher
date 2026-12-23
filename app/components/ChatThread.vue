<template>
  <ChatInstances v-if="choosing" @send="sendInstance" @cancel="choosing = false" />
  <div v-show="!choosing" class="flex min-h-0 flex-1 flex-col">
    <div ref="scroller" class="flex min-h-0 flex-1 flex-col overflow-y-auto px-5 py-4" @scroll.passive="onScroll">
      <div v-if="chat && !thread.loaded && thread.loading" class="mt-auto space-y-4" aria-hidden="true">
        <div v-for="n in 3" :key="n" class="flex gap-3">
          <span class="size-8 shrink-0 animate-pulse rounded-full bg-elevated" />
          <span class="flex-1 space-y-2">
            <span class="block h-3 w-1/4 animate-pulse rounded bg-elevated" />
            <span class="block h-3 animate-pulse rounded bg-elevated" :class="n % 2 ? 'w-2/3' : 'w-2/5'" />
          </span>
        </div>
      </div>

      <div v-else-if="thread.error && !thread.loaded" role="alert" class="m-auto flex max-w-[36ch] flex-col items-center gap-3 text-center text-[13px] text-error">
        {{ thread.error }}
        <UButton size="sm" color="neutral" variant="soft" icon="i-lucide-refresh-cw" :label="$t('common.retry')" @click="chat && chats.loadThread(chat.id)" />
      </div>

      <div v-else-if="!rows.length" class="m-auto flex flex-col items-center py-8 text-center">
        <UIcon name="i-lucide-message-circle" class="size-10 text-dimmed" />
        <p class="mt-4 text-sm font-medium text-highlighted">{{ $t('chat.emptyThread') }}</p>
        <p class="mt-1 max-w-[36ch] text-[13px] text-muted">{{ $t('chat.emptyThreadHint', { name }) }}</p>
      </div>

      <div v-else class="mt-auto" role="log" :aria-label="name">
        <div v-if="thread.more" class="flex justify-center pb-3">
          <UButton size="xs" color="neutral" variant="ghost" :label="$t('chat.older')" :loading="thread.loading" @click="older" />
        </div>

        <template v-for="row in rows" :key="row.key">
          <p v-if="row.day" class="pt-5 pb-1 text-center text-[13px] text-muted first:pt-0">{{ row.day }}</p>

          <p v-if="isChatNote(row.message)" class="py-2 text-center text-[13px] wrap-anywhere text-muted">
            {{ $t(`chat.note.${row.message.kind}`, { who: label(row.message), name: row.message.body ?? '' }) }}
          </p>

          <div
            v-else
            :data-message="row.message.id"
            class="group/message relative -mx-2 flex gap-3 rounded-lg px-2 py-0.5 transition-colors hover:bg-elevated/60 has-focus-visible:bg-elevated/60"
            :class="[{ 'mt-3': row.head }, found === row.message.id ? 'bg-primary/10' : '']"
          >
            <PersonAvatar v-if="row.head" :person="row.message.author" :size="32" class="mt-0.5" />
            <span v-else class="w-8 shrink-0" aria-hidden="true" />
            <div class="min-w-0 flex-1">
              <p v-if="row.head" class="flex items-baseline gap-2">
                <span class="truncate text-sm font-semibold text-highlighted">{{ label(row.message) }}</span>
                <span class="shrink-0 text-[13px] tabular-nums text-muted">{{ time(row.message.created) }}</span>
              </p>
              <button
                v-if="row.message.reply"
                type="button"
                class="flex max-w-full items-center gap-1.5 text-left text-[13px] text-muted transition-colors hover:text-highlighted"
                :aria-label="`${$t('chat.inReplyTo')}: ${replyText(row.message.reply)}`"
                @click="jump(row.message.reply.id)"
              >
                <UIcon name="i-lucide-corner-up-left" class="size-3.5 shrink-0" />
                <span v-if="row.message.reply.author" class="shrink-0 font-medium text-toned">{{ personLabel(row.message.reply.author) }}</span>
                <span class="min-w-0 truncate">{{ replyText(row.message.reply) }}</span>
              </button>
              <p v-if="row.message.body === null" class="text-sm text-dimmed">{{ $t('chat.deleted') }}</p>
              <ChatInstanceCard v-else-if="row.message.share" :share="row.message.share" :mine="row.message.author.id === chats.me.value" :class="{ 'opacity-60': row.message.state === 'sending' }" />
              <ChatWorldCard v-else-if="isWorldInvite(row.message.body)" :link="row.message.body" :mine="row.message.author.id === chats.me.value" :class="{ 'opacity-60': row.message.state === 'sending' }" />
              <p v-else-if="isEmojiOnly(row.message.body)" class="text-3xl leading-tight" :class="{ 'opacity-60': row.message.state === 'sending' }">{{ row.message.body }}</p>
              <p v-else class="text-sm wrap-anywhere whitespace-pre-wrap text-default" :class="{ 'opacity-60': row.message.state === 'sending' }"><template v-for="(part, i) in linkParts(row.message.body)" :key="i"><a v-if="part.href" :href="part.href" class="text-primary underline">{{ part.text }}</a><template v-else>{{ part.text }}</template></template></p>
              <div v-if="row.message.reactions.length" class="mt-1 flex flex-wrap gap-1">
                <button
                  v-for="r in row.message.reactions"
                  :key="r.emoji"
                  type="button"
                  class="flex h-6 items-center gap-1 rounded-full border px-2 text-[13px] tabular-nums transition-colors"
                  :class="r.users.includes(chats.me.value) ? 'border-primary bg-primary/15 text-highlighted' : 'border-default bg-elevated text-toned hover:border-(--ui-border-accented)'"
                  :aria-pressed="r.users.includes(chats.me.value)"
                  :aria-label="`${r.emoji} ${names(r.users)}`"
                  :title="names(r.users)"
                  @click="react(row.message, r.emoji)"
                >
                  <span class="text-sm leading-none">{{ r.emoji }}</span>{{ r.users.length }}
                </button>
              </div>
              <p v-if="row.message.state === 'failed'" role="alert" class="mt-1 flex flex-wrap items-center gap-x-2 text-[13px] text-error">
                <span class="min-w-0 wrap-anywhere">{{ $t('chat.notSent') }} {{ row.message.reason }}</span>
                <UButton size="xs" color="neutral" variant="soft" :label="$t('common.retry')" @click="chats.retry(row.message)" />
                <UButton size="xs" color="neutral" variant="ghost" :label="$t('chat.discard')" @click="chats.discard(row.message)" />
              </p>
            </div>
            <div
              v-if="row.message.id > 0 && row.message.body !== null"
              class="absolute -top-3 right-1 flex rounded-lg border border-default bg-muted transition-opacity group-hover/message:opacity-100 focus-within:opacity-100"
              :class="reacting === row.message.id ? 'opacity-100' : 'opacity-0'"
            >
              <UPopover :open="reacting === row.message.id" :content="{ side: 'top', align: 'end' }" @update:open="on => { reacting = on ? row.message.id : 0 }">
                <UButton size="xs" color="neutral" variant="ghost" icon="i-lucide-smile-plus" :aria-label="$t('chat.react')" :title="$t('chat.react')" />
                <template #content>
                  <EmojiPicker @pick="e => { reacting = 0; react(row.message, e) }" />
                </template>
              </UPopover>
              <UButton v-if="writable" size="xs" color="neutral" variant="ghost" icon="i-lucide-reply" :aria-label="$t('chat.reply')" :title="$t('chat.reply')" @click="reply(row.message)" />
              <UButton
                v-if="row.message.author.id === chats.me.value"
                size="xs"
                color="neutral"
                variant="ghost"
                icon="i-lucide-trash-2"
                :label="confirming === row.message.id ? $t('chat.deleteConfirm') : undefined"
                class="hover:text-error"
                :class="{ 'text-error': confirming === row.message.id }"
                :aria-label="$t('chat.deleteMessage')"
                :title="$t('chat.deleteMessage')"
                @click="erase(row.message)"
                @blur="confirming = 0"
                @mouseleave="confirming = 0"
              />
            </div>
          </div>
        </template>
      </div>
    </div>

    <p v-if="error" role="alert" class="shrink-0 px-5 pb-2 text-[13px] text-error">{{ error }}</p>

    <p v-if="!writable" class="shrink-0 border-t border-default px-5 py-4 text-center text-[13px] text-muted">{{ $t('chat.notWritable') }}</p>
    <form v-else class="shrink-0 border-t border-default p-3" @submit.prevent="submit">
      <p v-if="answering" class="flex items-center gap-2 pb-2 pl-1 text-[13px] text-muted">
        <UIcon name="i-lucide-corner-up-left" class="size-3.5 shrink-0" />
        <span class="min-w-0 flex-1 truncate"><span class="font-medium text-toned">{{ label(answering) }}</span> {{ replyText(answering) }}</span>
        <UButton icon="i-lucide-x" color="neutral" variant="ghost" size="xs" square :aria-label="$t('chat.cancelReply')" :title="$t('chat.cancelReply')" @click="() => { answering = null }" />
      </p>
      <div class="flex items-end gap-1">
        <UPopover v-model:open="emojiOpen" :content="{ side: 'top', align: 'start' }">
          <UButton icon="i-lucide-smile" color="neutral" variant="ghost" square :aria-label="$t('chat.emoji')" :title="$t('chat.emoji')" />
          <template #content>
            <EmojiPicker @pick="insert" />
          </template>
        </UPopover>
        <UButton icon="i-lucide-package-plus" color="neutral" variant="ghost" square :aria-label="$t('chat.sendInstance')" :title="$t('chat.sendInstance')" @click="() => { choosing = true }" />
        <UTextarea
          ref="input"
          v-model="draft"
          autoresize
          :rows="1"
          :maxrows="6"
          :maxlength="CHAT_TEXT_MAX"
          class="mx-1 min-w-0 flex-1"
          :placeholder="$t('chat.placeholder', { name })"
          :aria-label="$t('chat.placeholder', { name })"
          @keydown.enter="onEnter"
          @keydown.esc="onEsc"
        />
        <UButton type="submit" color="neutral" variant="soft" icon="i-lucide-send-horizontal" square :loading="opening" :disabled="!draft.trim()" :aria-label="$t('spectra.send')" :title="$t('spectra.send')" />
      </div>
    </form>
  </div>
</template>

<script setup lang="ts">
import type { ChatMessage, ChatShare, ChatTarget } from '~/composables/useChats'

const props = defineProps<{ target: ChatTarget, name: string, writable: boolean }>()

const GROUP_MS = 5 * 60_000

const { t } = useI18n()
const chats = useChats()
const { time, day } = useChatTime()

const chat = computed(() => chats.chatOf(props.target))
const thread = computed(() => chats.thread(chat.value?.id ?? ''))
const label = (m: ChatMessage) => personLabel(m.author)

const rows = computed(() => thread.value.items.map((message, i, all) => {
  const before = all[i - 1]
  const newDay = !before || new Date(before.created).toDateString() !== new Date(message.created).toDateString()
  return {
    key: message.nonce ?? message.id,
    message,
    day: newDay ? day(message.created) : '',
    head: newDay || isChatNote(before) || !!message.reply || before.author.id !== message.author.id || message.created - before.created > GROUP_MS,
  }
}))

const draft = computed({
  get: () => chats.drafts.value[chats.draftKey(props.target)] ?? '',
  set: (text) => { chats.drafts.value = { ...chats.drafts.value, [chats.draftKey(props.target)]: text } },
})

const error = ref('')
const opening = ref(false)
const input = ref<{ textareaRef?: HTMLTextAreaElement } | null>(null)

function onEnter(e: KeyboardEvent) {
  // Enter also confirms a composed character (Chinese, Japanese).
  if (e.shiftKey || e.isComposing) return
  e.preventDefault()
  submit()
}

async function submit() {
  const text = draft.value.trim()
  if (!text || opening.value) return
  const target = props.target
  const key = chats.draftKey(target)
  const replyTo = answering.value
  error.value = ''
  answering.value = null
  opening.value = !chat.value
  chats.drafts.value = { ...chats.drafts.value, [key]: '' }
  stuck = true
  try {
    await chats.send(target, { text, replyTo })
  } catch (e) {
    // No chat could be opened, so there is no message to retry: the text goes back.
    chats.drafts.value = { ...chats.drafts.value, [key]: text }
    error.value = errorText(e)
  } finally {
    opening.value = false
  }
}

async function sendInstance(share: ChatShare) {
  const replyTo = answering.value
  choosing.value = false
  answering.value = null
  error.value = ''
  stuck = true
  await chats.send(props.target, { share, replyTo }).catch((e) => { error.value = errorText(e) })
}

// --- replies, emoji and reactions ------------------------------------------------
const choosing = ref(false)
const answering = ref<ChatMessage | null>(null)
const emojiOpen = ref(false)
const reacting = ref(0)

function reply(message: ChatMessage) {
  answering.value = message
  input.value?.textareaRef?.focus({ preventScroll: true })
}
function onEsc(e: KeyboardEvent) {
  if (!answering.value) return
  // The first Esc gives up the reply, the next one closes the panel.
  e.preventDefault()
  answering.value = null
}
// Deleted while it was being answered.
watch(() => thread.value.items.find(m => m.id === answering.value?.id)?.body, (body) => {
  if (answering.value && body === null) answering.value = null
})

const replyText = (r: { body: string | null }) => isWorldInvite(r.body) ? t('friendWorld.message') : r.body ?? t('chat.replyGone')
const names = (ids: string[]) => ids.map(id =>
  id === chats.me.value ? t('chat.you') : personLabel(chat.value?.members.find(m => m.id === id) ?? null)).join(', ')

const found = ref(0)
let fade: ReturnType<typeof setTimeout> | null = null
function jump(id: number) {
  const el = scroller.value?.querySelector(`[data-message="${id}"]`)
  if (!el) return
  el.scrollIntoView({ block: 'center' })
  found.value = id
  if (fade) clearTimeout(fade)
  fade = setTimeout(() => { found.value = 0 }, 1500)
}
onBeforeUnmount(() => { if (fade) clearTimeout(fade) })

async function react(message: ChatMessage, emoji: string) {
  error.value = ''
  await chats.react(message, emoji).catch((e) => { error.value = errorText(e) })
}

function insert(emoji: string) {
  const el = input.value?.textareaRef
  const at = el?.selectionStart ?? draft.value.length
  draft.value = draft.value.slice(0, at) + emoji + draft.value.slice(el?.selectionEnd ?? at)
  emojiOpen.value = false
  // After the popover has handed the focus back to its button.
  setTimeout(() => {
    el?.focus({ preventScroll: true })
    el?.setSelectionRange(at + emoji.length, at + emoji.length)
  }, 50)
}

const confirming = ref(0)
async function erase(message: ChatMessage) {
  if (confirming.value !== message.id) {
    confirming.value = message.id
    return
  }
  confirming.value = 0
  error.value = ''
  await chats.remove(message).catch((e) => { error.value = errorText(e) })
}

// --- scrolling -------------------------------------------------------------------
const scroller = ref<HTMLElement | null>(null)
// Follows new messages until the reader scrolls up to read older ones.
let stuck = true
function onScroll() {
  const el = scroller.value
  if (!el) return
  stuck = el.scrollHeight - el.scrollTop - el.clientHeight < 60
  if (el.scrollTop < 80 && thread.value.more) older()
}

async function older() {
  const el = scroller.value
  if (!el || !chat.value || thread.value.loading) return
  const height = el.scrollHeight
  const top = el.scrollTop
  await chats.loadOlder(chat.value.id)
  await nextTick()
  el.scrollTop = top + el.scrollHeight - height
}

const follow = () => { if (stuck && scroller.value) scroller.value.scrollTop = scroller.value.scrollHeight }
watch(rows, () => nextTick(follow), { immediate: true })
// The box shrinks as the message being written grows.
let resize: ResizeObserver | null = null
onMounted(() => {
  resize = new ResizeObserver(follow)
  resize.observe(scroller.value!)
})
onBeforeUnmount(() => resize?.disconnect())

// --- reading ---------------------------------------------------------------------
const read = () => { if (chat.value && thread.value.loaded && document.hasFocus()) chats.markRead(chat.value.id) }
watch([() => chat.value?.id, () => props.target.id], ([id], old) => {
  stuck = true
  confirming.value = 0
  error.value = ''
  reacting.value = 0
  if (props.target.id !== old?.[1]) {
    answering.value = null
    choosing.value = false
  }
  if (id && (id !== old?.[0] || !thread.value.loaded)) chats.loadThread(id)
  nextTick(() => input.value?.textareaRef?.focus({ preventScroll: true }))
}, { immediate: true })
watch([() => chat.value?.last?.id, () => chat.value?.unread, () => thread.value.loaded], read, { immediate: true })
onMounted(() => window.addEventListener('focus', read))
onBeforeUnmount(() => window.removeEventListener('focus', read))
</script>
