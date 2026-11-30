import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow, UserAttentionType } from '@tauri-apps/api/window'

export interface ChatPerson { id: string, name: string | null, username: string | null, image: string | null }

/** A pack sent as a message. */
export interface ChatShare {
  code: string
  name: string
  mcVersion: string | null
  loader: string | null
  mods: number
  /** Null once the pack has expired or was taken back. */
  revision: number | null
}

export interface ChatMessage {
  /** Negative while it has not reached the server. */
  id: number
  chat: string
  author: ChatPerson
  kind: 'text' | 'instance' | 'created' | 'added' | 'left' | 'removed' | 'renamed'
  body: string | null
  share: ChatShare | null
  /** `body` is null when the message answered is gone. */
  reply: { id: number, author: ChatPerson | null, body: string | null } | null
  reactions: { emoji: string, users: string[] }[]
  created: number
  nonce?: string
  state?: 'sending' | 'failed'
  /** Why it was not sent. */
  reason?: string
}

export interface Chat {
  id: string
  kind: 'dm' | 'group'
  name: string | null
  ownerId: string | null
  members: ChatPerson[]
  last: ChatMessage | null
  unread: number
  updated: number
  writable: boolean
}

/** A person rather than their chat, which may not exist until the first message. */
export type ChatTarget = { kind: 'person' | 'group', id: string }

interface Thread { items: ChatMessage[], more: boolean, loaded: boolean, loading: boolean, error: string }

interface ChatEvent {
  type: 'message' | 'changed' | 'deleted' | 'read' | 'chat'
  chat: string
  id?: number
  nonce?: string
  message?: ChatMessage
}

export const CHAT_TEXT_MAX = 2000
export const CHAT_NAME_MAX = 60
export const CHAT_MEMBERS_MAX = 20

/** A line about the group rather than something somebody said. */
export const isChatNote = (m: Pick<ChatMessage, 'kind'>) => m.kind !== 'text' && m.kind !== 'instance'

/** The page that just arrived wins; older messages stay only if they connect to it. */
export function mergePage(known: ChatMessage[], page: ChatMessage[]): ChatMessage[] {
  const waiting = known.filter(m => m.id < 0)
  const stored = known.filter(m => m.id > 0)
  const first = page[0]?.id ?? Infinity
  const connects = stored.some(m => m.id >= first)
  return [...(connects ? stored.filter(m => m.id < first) : []), ...page, ...waiting]
}

let listening = false

export const useChats = () => {
  const account = useSpectraAccount()
  const chats = useState<Chat[]>('chats', () => [])
  const loaded = useState('chats-loaded', () => false)
  /** The server answered about chats at least once; it may not have them. */
  const available = useState('chats-available', () => false)
  const error = useState('chats-error', () => '')
  const threads = useState<Record<string, Thread>>('chat-threads', () => ({}))
  const drafts = useState<Record<string, string>>('chat-drafts', () => ({}))

  const me = computed(() => account.user.value?.id ?? '')
  const unread = computed(() => chats.value.reduce((sum, c) => sum + c.unread, 0))

  const find = (id: string) => chats.value.find(c => c.id === id)
  const peerOf = (chat: Chat) => chat.members.find(m => m.id !== me.value) ?? null
  const chatOf = (target: ChatTarget) => target.kind === 'group'
    ? chats.value.find(c => c.kind === 'group' && c.id === target.id)
    : chats.value.find(c => c.kind === 'dm' && peerOf(c)?.id === target.id)
  const targetOf = (chat: Chat): ChatTarget =>
    chat.kind === 'group' ? { kind: 'group', id: chat.id } : { kind: 'person', id: peerOf(chat)?.id ?? '' }
  const draftKey = (target: ChatTarget) => `${target.kind}:${target.id}`

  const thread = (id: string): Thread =>
    threads.value[id] ?? { items: [], more: false, loaded: false, loading: false, error: '' }
  function patch(id: string, change: Partial<Thread>) {
    threads.value = { ...threads.value, [id]: { ...thread(id), ...change } }
  }

  function put(chat: Chat) {
    chats.value = [chat, ...chats.value.filter(c => c.id !== chat.id)].sort((a, b) => b.updated - a.updated)
    return chat
  }
  function patchChat(id: string, change: Partial<Chat>) {
    const chat = find(id)
    if (chat) put({ ...chat, ...change })
  }

  async function load() {
    const who = me.value
    if (!who) return
    try {
      const res = await account.api<{ chats: Chat[] }>('GET', '/api/chats')
      if (who !== me.value) return
      // A direct chat opened here but still empty is not in the server's list.
      const empty = chats.value.filter(c => c.kind === 'dm' && !c.last && !res.chats.some(n => n.id === c.id))
      chats.value = [...res.chats, ...empty].sort((a, b) => b.updated - a.updated)
      available.value = true
      error.value = ''
    } catch (e) {
      error.value = errorText(e)
    } finally {
      loaded.value = true
    }
  }

  /** The newest page, joined to what is already there. */
  async function loadThread(id: string) {
    if (thread(id).loading) return
    patch(id, { loading: true, error: '' })
    try {
      const res = await account.api<{ messages: ChatMessage[], more: boolean }>('GET', `/api/chats/${id}/messages`)
      const before = thread(id)
      const items = mergePage(before.items, res.messages)
      const kept = items[0]?.id !== undefined && items[0].id === before.items[0]?.id && before.loaded
      patch(id, { items, more: kept ? before.more : res.more, loaded: true })
    } catch (e) {
      patch(id, { error: errorText(e) })
    } finally {
      patch(id, { loading: false })
    }
  }

  async function loadOlder(id: string) {
    const { items, more, loading } = thread(id)
    const first = items.find(m => m.id > 0)
    if (!more || loading || !first) return
    patch(id, { loading: true })
    try {
      const res = await account.api<{ messages: ChatMessage[], more: boolean }>('GET', `/api/chats/${id}/messages?before=${first.id}`)
      patch(id, { items: [...res.messages, ...thread(id).items], more: res.more })
    } catch (e) {
      patch(id, { error: errorText(e) })
    } finally {
      patch(id, { loading: false })
    }
  }

  function receive(message: ChatMessage, nonce?: string) {
    const t = thread(message.chat)
    const rest = t.items.filter(m => m.id !== message.id && (!nonce || m.nonce !== nonce))
    const stored = [...rest.filter(m => m.id > 0), message].sort((a, b) => a.id - b.id)
    patch(message.chat, { items: [...stored, ...rest.filter(m => m.id < 0)] })
  }

  async function deliver(message: ChatMessage) {
    const nonce = message.nonce!
    const set = (state: ChatMessage['state'], reason?: string) => patch(message.chat, {
      items: thread(message.chat).items.map(m => (m.nonce === nonce ? { ...m, state, reason } : m)),
    })
    set('sending')
    try {
      const res = await account.api<{ message: ChatMessage }>('POST', `/api/chats/${message.chat}/messages`, {
        body: message.share ? undefined : message.body,
        share: message.share?.code,
        replyTo: message.reply?.id,
        nonce,
      })
      receive(res.message, nonce)
      const chat = find(message.chat)
      if (chat && (chat.last?.id ?? 0) < res.message.id) patchChat(chat.id, { last: res.message, updated: res.message.created, unread: 0 })
    } catch (e) {
      set('failed', errorText(e))
    }
  }

  async function send(target: ChatTarget, draft: { text?: string, share?: ChatShare, replyTo?: ChatMessage | null }) {
    const chat = chatOf(target)
      ?? put((await account.api<{ chat: Chat }>('POST', '/api/chats', { userId: target.id })).chat)
    const { id, name, username, image } = account.user.value!
    const message: ChatMessage = {
      id: -Date.now(), chat: chat.id, author: { id, name, username, image }, kind: draft.share ? 'instance' : 'text',
      body: draft.share?.name ?? draft.text ?? '', share: draft.share ?? null, reactions: [],
      reply: draft.replyTo ? { id: draft.replyTo.id, author: draft.replyTo.author, body: draft.replyTo.body } : null,
      created: Date.now(), nonce: crypto.randomUUID(), state: 'sending',
    }
    patch(chat.id, { items: [...thread(chat.id).items, message] })
    await deliver(message)
  }

  const retry = (message: ChatMessage) => deliver(message)
  function discard(message: ChatMessage) {
    patch(message.chat, { items: thread(message.chat).items.filter(m => m.nonce !== message.nonce) })
  }

  async function react(message: ChatMessage, emoji: string) {
    const mine = message.reactions.some(r => r.emoji === emoji && r.users.includes(me.value))
    const others = message.reactions.filter(r => r.emoji !== emoji)
    const users = (message.reactions.find(r => r.emoji === emoji)?.users ?? []).filter(u => u !== me.value)
    if (!mine) users.push(me.value)
    // Shown at once; the server's answer replaces it, or the old state comes back.
    replace({
      ...message,
      reactions: [...others, ...(users.length ? [{ emoji, users }] : [])].sort((a, b) => (a.emoji < b.emoji ? -1 : 1)),
    })
    try {
      replace((await account.api<{ message: ChatMessage }>('POST',
        `/api/chats/${message.chat}/messages/${message.id}/reactions`, { emoji, on: !mine })).message)
    } catch (e) {
      replace(message)
      throw e
    }
  }

  function replace(message: ChatMessage) {
    patch(message.chat, { items: thread(message.chat).items.map(m => (m.id === message.id ? message : m)) })
  }

  function erase(chatId: string, id: number) {
    patch(chatId, {
      items: thread(chatId).items.map((m) => {
        if (m.id === id) return { ...m, body: null, share: null, reply: null, reactions: [] }
        return m.reply?.id === id ? { ...m, reply: { ...m.reply, body: null } } : m
      }),
    })
    const chat = find(chatId)
    if (chat?.last?.id === id) patchChat(chatId, { last: { ...chat.last, body: null } })
  }

  async function remove(message: ChatMessage) {
    await account.api('DELETE', `/api/chats/${message.chat}/messages/${message.id}`)
    erase(message.chat, message.id)
  }

  async function markRead(id: string) {
    const chat = find(id)
    if (!chat?.unread || !chat.last) return
    patchChat(id, { unread: 0 })
    await account.api('POST', `/api/chats/${id}/read`, { upTo: chat.last.id }).catch(() => {})
  }

  const createGroup = async (name: string, userIds: string[]) =>
    put((await account.api<{ chat: Chat }>('POST', '/api/chats', { name, userIds })).chat)
  const addPeople = async (id: string, userIds: string[]) =>
    put((await account.api<{ chat: Chat }>('POST', `/api/chats/${id}/members`, { userIds })).chat)
  const rename = async (id: string, name: string) =>
    put((await account.api<{ chat: Chat }>('PATCH', `/api/chats/${id}`, { name })).chat)
  async function removePerson(id: string, userId: string) {
    await account.api('DELETE', `/api/chats/${id}/members/${userId}`)
    if (userId === me.value) chats.value = chats.value.filter(c => c.id !== id)
    else await load()
  }

  function apply(event: ChatEvent) {
    const chat = find(event.chat)
    if (event.type === 'message' && event.message) {
      const { message } = event
      if (thread(message.chat).loaded) receive(message, event.nonce)
      const mine = message.author.id === me.value
      if (!mine && !isChatNote(message)) callAttention()
      if (!chat) return void load()
      if ((chat.last?.id ?? 0) >= message.id) return
      patchChat(chat.id, {
        last: message,
        updated: message.created,
        unread: mine ? 0 : chat.unread + (isChatNote(message) ? 0 : 1),
      })
    } else if (event.type === 'changed' && event.message) {
      replace(event.message)
    } else if (event.type === 'deleted') {
      erase(event.chat, event.id!)
      if (chat?.unread) load()
    } else if (event.type === 'read' && chat) {
      if (event.id! >= (chat.last?.id ?? 0)) patchChat(chat.id, { unread: 0 })
      else load()
    } else if (event.type === 'chat') {
      load()
    }
  }

  function callAttention() {
    const win = getCurrentWindow()
    if (win.label !== 'main' || document.hasFocus() || account.presence.value === 'dnd') return
    win.requestUserAttention(UserAttentionType.Informational).catch(() => {})
  }

  /** Once per window; the connection itself is shared by all of them. */
  async function start() {
    load()
    invoke('chat_start').catch(() => {})
    if (listening) return
    listening = true
    await listen<ChatEvent>('chat://event', e => apply(e.payload))
    // Connected, perhaps after a gap: catch up on whatever was missed.
    await listen('chat://ready', () => {
      load()
      for (const [id, t] of Object.entries(threads.value)) if (t.loaded) loadThread(id)
    })
  }

  function clear() {
    chats.value = []
    threads.value = {}
    drafts.value = {}
    loaded.value = false
    available.value = false
    error.value = ''
  }

  const openWindow = (target: ChatTarget | null = null) => invoke('open_chat_window', { target })

  return {
    chats, loaded, available, error, unread, me, drafts,
    find, peerOf, chatOf, targetOf, draftKey, thread,
    load, loadThread, loadOlder, send, retry, discard, remove, react, markRead,
    createGroup, addPeople, rename, removePerson, start, clear, openWindow,
  }
}

export function useChatTime() {
  const { locale } = useI18n()
  const isToday = (ms: number) => new Date(ms).toDateString() === new Date().toDateString()
  const time = (ms: number) => new Intl.DateTimeFormat(locale.value, { hour: '2-digit', minute: '2-digit' }).format(ms)
  const day = (ms: number) => {
    const days = Math.round((new Date(ms).setHours(0, 0, 0, 0) - new Date().setHours(0, 0, 0, 0)) / 86_400_000)
    const label = days > -2
      ? new Intl.RelativeTimeFormat(locale.value, { numeric: 'auto' }).format(days, 'day')
      : new Intl.DateTimeFormat(locale.value, { day: 'numeric', month: 'long', year: days < -300 ? 'numeric' : undefined }).format(ms)
    return label.charAt(0).toLocaleUpperCase(locale.value) + label.slice(1)
  }
  const short = (ms: number) => isToday(ms) ? time(ms) : new Intl.DateTimeFormat(locale.value, { day: 'numeric', month: 'short' }).format(ms)
  return { time, day, short }
}
