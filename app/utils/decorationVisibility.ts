export const PLAYER_PARTS = ['head'] as const
export type PlayerPart = typeof PLAYER_PARTS[number]

export function decorationHiddenParts(geometry: unknown): PlayerPart[] {
  const parts = (geometry as any)?.['minecraft:geometry']?.[0]?.description?.spectra_hidden_parts
  if (parts === undefined) return []
  if (!Array.isArray(parts) || parts.length > PLAYER_PARTS.length || parts.some(part => !PLAYER_PARTS.includes(part)) || new Set(parts).size !== parts.length) throw new Error('Invalid hidden player parts')
  return parts
}
