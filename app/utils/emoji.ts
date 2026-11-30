export interface Emoji { unicode: string, label: string, tags?: string[], group: number }
export interface EmojiSet { groups: { key: string, label: string, emojis: Emoji[] }[], all: Emoji[] }

type Raw = { unicode: string, label: string, tags?: string[], group?: number, order?: number }
type Messages = { groups: { key: string, message: string, order: number }[] }

// One file per language of the launcher; only the one in use is read.
const SETS: Record<string, () => Promise<[{ default: unknown }, { default: unknown }]>> = {
  en: () => Promise.all([import('emojibase-data/en/compact.json'), import('emojibase-data/en/messages.json')]),
  pl: () => Promise.all([import('emojibase-data/pl/compact.json'), import('emojibase-data/pl/messages.json')]),
  de: () => Promise.all([import('emojibase-data/de/compact.json'), import('emojibase-data/de/messages.json')]),
  es: () => Promise.all([import('emojibase-data/es/compact.json'), import('emojibase-data/es/messages.json')]),
  fr: () => Promise.all([import('emojibase-data/fr/compact.json'), import('emojibase-data/fr/messages.json')]),
  zh: () => Promise.all([import('emojibase-data/zh/compact.json'), import('emojibase-data/zh/messages.json')]),
  ru: () => Promise.all([import('emojibase-data/ru/compact.json'), import('emojibase-data/ru/messages.json')]),
}

const COMPONENT_GROUP = 2
const FLAG_GROUP = 9
const RECENT = 'spectra-emoji-recent'
const RECENT_MAX = 16
const FIRST = ['👍', '❤️', '😂', '🔥', '😮', '😢']

// Constructed at run time: an older webview does not know the `v` flag.
function pattern(source: string): RegExp | null {
  try {
    return new RegExp(source, 'v')
  } catch {
    return null
  }
}
const ONE = pattern('^\\p{RGI_Emoji}$')
const FEW = pattern('^(?:\\p{RGI_Emoji}\\s*){1,3}$')

/** A message that is nothing but up to three emoji. */
export const isEmojiOnly = (text: string) => text.length <= 40 && !!FEW?.test(text.trim())

/** `flags` is off where the system has no flag glyphs and would show letters. */
export async function loadEmoji(locale: string, flags: boolean): Promise<EmojiSet> {
  const [{ default: raw }, { default: messages }] = await (SETS[locale] ?? SETS.en!)()
  const all = (raw as Raw[])
    .filter((e): e is Raw & { group: number } => e.group !== undefined && e.group !== COMPONENT_GROUP
      && (flags || e.group !== FLAG_GROUP)
      // Newer than this system draws, or than the server accepts as one emoji.
      && (!ONE || ONE.test(e.unicode)))
    .sort((a, b) => (a.order ?? 0) - (b.order ?? 0))
  const groups = (messages as Messages).groups
    .map(g => ({
      key: g.key,
      label: g.message.charAt(0).toLocaleUpperCase(locale) + g.message.slice(1),
      emojis: all.filter(e => e.group === g.order),
    }))
    .filter(g => g.emojis.length)
  return { groups, all }
}

export function recentEmoji(): string[] {
  try {
    const list = JSON.parse(localStorage.getItem(RECENT) ?? '[]')
    return Array.isArray(list) && list.length ? list : FIRST
  } catch {
    return FIRST
  }
}

export function rememberEmoji(emoji: string) {
  localStorage.setItem(RECENT, JSON.stringify([emoji, ...recentEmoji().filter(e => e !== emoji)].slice(0, RECENT_MAX)))
}
