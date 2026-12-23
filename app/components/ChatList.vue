<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <div class="shrink-0 space-y-3 px-5 pt-4 pb-3">
      <UInput v-model="query" icon="i-lucide-search" class="w-full" :placeholder="$t('chat.search')" :aria-label="$t('chat.search')" @keydown.esc="onEsc" />
      <div role="tablist" class="flex rounded-lg bg-default p-0.5 ring ring-default ring-inset">
        <button
          v-for="key in TABS"
          :id="`${uid}-tab-${key}`"
          :key="key"
          type="button"
          role="tab"
          :aria-selected="tab === key"
          :aria-controls="`${uid}-list`"
          class="min-w-0 flex-1 truncate rounded-md px-2.5 py-1 text-[13px] font-medium transition-colors"
          :class="tab === key ? 'bg-accented text-highlighted' : 'text-muted hover:text-highlighted'"
          @click="tab = key"
        >
          {{ $t(`chat.tab.${key}`) }}
        </button>
      </div>
    </div>

    <div :id="`${uid}-list`" role="tabpanel" :aria-labelledby="`${uid}-tab-${tab}`" class="min-h-0 flex-1 overflow-y-auto px-2 pb-3">
      <button v-if="tab === 'friends'" type="button" :class="[ROW, 'hover:bg-elevated']" @click="emit('addFriend')">
        <span class="flex size-10 shrink-0 items-center justify-center rounded-full border border-dashed border-(--ui-border-accented) text-muted"><UIcon name="i-lucide-user-plus" class="size-4.5" /></span>
        <span class="min-w-0 flex-1 truncate font-medium text-default">{{ $t('spectra.addFriend') }}</span>
      </button>
      <button v-if="tab === 'groups'" type="button" :class="[ROW, 'hover:bg-elevated']" @click="emit('newGroup')">
        <span class="flex size-10 shrink-0 items-center justify-center rounded-full border border-dashed border-(--ui-border-accented) text-muted"><UIcon name="i-lucide-plus" class="size-4.5" /></span>
        <span class="min-w-0 flex-1 truncate font-medium text-default">{{ $t('chat.newGroup') }}</span>
      </button>

      <template v-if="tab !== 'friends' && !chats.loaded.value">
        <div v-for="n in 4" :key="n" :class="ROW" aria-hidden="true">
          <span class="size-10 shrink-0 animate-pulse rounded-full bg-elevated" />
          <span class="flex-1 space-y-2">
            <span class="block h-3 w-2/5 animate-pulse rounded bg-elevated" />
            <span class="block h-3 w-3/5 animate-pulse rounded bg-elevated" />
          </span>
        </div>
      </template>
      <div v-else-if="tab !== 'friends' && chats.error.value && !chats.chats.value.length" role="alert" class="flex flex-col items-start gap-3 px-3 py-4 text-[13px] text-error">
        {{ chats.error.value }}
        <UButton size="sm" color="neutral" variant="soft" icon="i-lucide-refresh-cw" :label="$t('common.retry')" @click="chats.load()" />
      </div>

      <ul v-else>
        <li v-for="row in rows" :key="row.key">
          <button
            type="button"
            :class="[ROW, isSelected(row.target) ? 'bg-primary/10' : 'hover:bg-elevated']"
            :aria-current="isSelected(row.target) || undefined"
            @click="emit('select', row.target)"
          >
            <GroupAvatar v-if="row.group" :chat="row.group" />
            <PersonAvatar v-else :person="row.person" :size="40" :status="row.status" :class="{ 'opacity-60': row.status === 'offline' && !row.unread }" />
            <span class="min-w-0 flex-1">
              <span class="flex items-baseline gap-2">
                <span class="min-w-0 flex-1 truncate text-sm text-highlighted" :class="row.unread ? 'font-semibold' : 'font-medium'">{{ row.name }}</span>
                <span v-if="row.at" class="shrink-0 text-[13px] tabular-nums text-muted">{{ short(row.at) }}</span>
              </span>
              <span class="flex items-center gap-2">
                <span class="min-w-0 flex-1 truncate text-[13px]" :class="row.unread ? 'text-default' : 'text-muted'">{{ row.line }}</span>
                <span v-if="row.unread" class="flex h-4 min-w-4 shrink-0 items-center justify-center rounded-full bg-primary px-1 text-[11px] font-semibold tabular-nums text-inverted">{{ row.unread > 99 ? '99+' : row.unread }}</span>
              </span>
            </span>
          </button>
        </li>
      </ul>

      <p v-if="ready && !rows.length" class="px-3 py-4 text-[13px] text-muted">
        {{ query.trim() ? $t('chat.noMatches') : $t(`chat.none.${tab}`) }}
      </p>
    </div>
  </div>
</template>

<script setup lang="ts">
import type { Chat, ChatMessage, ChatTarget } from '~/composables/useChats'

const props = defineProps<{ selected?: ChatTarget | null }>()
const emit = defineEmits<{ select: [target: ChatTarget], newGroup: [], addFriend: [] }>()

const ROW = 'flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left transition-colors'
const TABS = ['chats', 'friends', 'groups'] as const

const { t } = useI18n()
const uid = useId()
const chats = useChats()
const friends = useFriends()
const { short } = useChatTime()

const tab = useState<typeof TABS[number]>('chat-list-tab', () => 'chats')
const query = ref('')
function onEsc(e: KeyboardEvent) {
  if (!query.value) return
  e.preventDefault()
  query.value = ''
}

const ready = computed(() => tab.value === 'friends' ? friends.loaded.value : chats.loaded.value && !(chats.error.value && !chats.chats.value.length))
const isSelected = (target: ChatTarget) => props.selected?.kind === target.kind && props.selected.id === target.id

function preview(message: ChatMessage | null, group: boolean): string {
  if (!message) return ''
  const who = message.author.id === chats.me.value ? t('chat.you') : personLabel(message.author)
  if (isChatNote(message)) return t(`chat.note.${message.kind}`, { who: personLabel(message.author), name: message.body ?? '' })
  const text = message.body === null ? t('chat.deleted')
    : message.kind === 'instance' ? t('chat.sentInstance', { name: message.body })
      : isWorldInvite(message.body) ? t('friendWorld.message') : message.body
  return group || message.author.id === chats.me.value ? `${who}: ${text}` : text
}

function chatRow(chat: Chat) {
  const group = chat.kind === 'group'
  const person = chats.peerOf(chat)
  const friend = friends.friends.value.find(f => f.id === person?.id)
  return {
    key: chat.id,
    target: chats.targetOf(chat),
    group: group ? chat : null,
    person: friend ?? person,
    status: friend?.status,
    name: group ? chat.name ?? t('chat.group') : personLabel(person),
    line: preview(chat.last, group),
    at: chat.last?.created ?? 0,
    unread: chat.unread,
  }
}

const friendRow = (f: (typeof friends.friends.value)[number]) => ({
  key: `f${f.id}`,
  target: { kind: 'person' as const, id: f.id },
  group: null,
  person: f,
  status: f.status,
  name: personLabel(f),
  line: t(`spectra.status.${f.status}`),
  at: 0,
  unread: chats.chatOf({ kind: 'person', id: f.id })?.unread ?? 0,
})

const rows = computed(() => {
  const q = query.value.trim().toLowerCase()
  const everyone = [...friends.starred.value, ...friends.others.value]
  const talked = chats.chats.value.filter(c => c.last || c.kind === 'group')
  const all = tab.value === 'friends'
    ? everyone.map(friendRow)
    : tab.value === 'groups'
      ? talked.filter(c => c.kind === 'group').map(chatRow)
      // Searching here also finds friends nobody has written to yet.
      : [...talked.map(chatRow), ...(q ? everyone.filter(f => !chats.chatOf({ kind: 'person', id: f.id })?.last).map(friendRow) : [])]
  return q ? all.filter(r => r.name.toLowerCase().includes(q)) : all
})
</script>
