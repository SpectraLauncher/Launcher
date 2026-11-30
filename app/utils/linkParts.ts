/** Splits a message into plain text and web addresses, so it never has to be rendered as HTML. */
export function linkParts(text: string): { text: string, href?: string }[] {
  const parts: { text: string, href?: string }[] = []
  let end = 0
  for (const match of text.matchAll(/https?:\/\/[^\s<>"]+/gi)) {
    // Punctuation after an address belongs to the sentence.
    const url = match[0].replace(/[.,!?:;'")\]]+$/, '')
    if (!URL.canParse(url)) continue
    if (match.index > end) parts.push({ text: text.slice(end, match.index) })
    parts.push({ text: url, href: url })
    end = match.index + url.length
  }
  if (end < text.length) parts.push({ text: text.slice(end) })
  return parts
}
