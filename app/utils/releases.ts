/** Splits release.txt into versions, newest first as it is written. */
export function parseReleases(text: string): { version: string, body: string }[] {
  return text
    .split(/^##\s+/m)
    .map((part) => {
      const [head = '', ...rest] = part.split(/\r?\n/)
      return { version: /v(\d+\.\d+\.\d+(?:-\d+)?)/.exec(head)?.[1] ?? '', body: rest.join('\n').trim() }
    })
    .filter(r => r.version && r.body)
}
