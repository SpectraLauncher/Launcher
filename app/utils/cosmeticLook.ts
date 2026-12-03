/**
 * How the Spectra website wardrobe asks a cosmetic to look: render
 * instructions that need no knowledge of the cosmetic. The game mod reads the
 * same shape (Look.java); Spectra-Web makes it in decoration-options.ts.
 */
export interface CosmeticLook {
  colors?: { layer: 'base' | 'glow' | 'particles', from: string, to: string }[]
  /** Colors of the color_<n> channels, in channel order. */
  tints?: string[]
  hide?: string[]
  glow?: false
  outline?: string
  mirror?: true
  /** Pixels the whole model is raised by. */
  height?: number
  /** The design of a cape decoration: a preset id, or `upload:<sha512>` of the player's own picture. */
  cape?: string
}

type Rgb = [number, number, number]

const hex = (value: string): Rgb => [1, 3, 5].map(i => Number.parseInt(value.slice(i, i + 2), 16) / 255) as Rgb

function toHsv([r, g, b]: Rgb): Rgb {
  const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min
  const h = d === 0 ? 0 : max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4
  return [h / 6, max === 0 ? 0 : d / max, max]
}

function toRgb([h, s, v]: Rgb): Rgb {
  const i = Math.floor(h * 6), f = h * 6 - i, p = v * (1 - s), q = v * (1 - f * s), t = v * (1 - (1 - f) * s)
  return ([[v, t, p], [q, v, p], [p, v, t], [p, q, v], [t, p, v], [v, p, q]] as Rgb[])[((i % 6) + 6) % 6]!
}

/** Moves 0–1 RGB colors of one layer the way its authored average moves to the chosen color. */
export function cosmeticShift(look: CosmeticLook | undefined, layer: 'base' | 'glow' | 'particles'): ((rgb: Rgb) => Rgb) | null {
  const color = look?.colors?.find(entry => entry.layer === layer)
  if (!color || color.from.toLowerCase() === color.to.toLowerCase()) return null
  const [fh, fs, fv] = toHsv(hex(color.from)), [th, ts, tv] = toHsv(hex(color.to))
  const clamp = (value: number) => Math.min(1, Math.max(0, value))
  return (rgb) => {
    const [h, s, v] = toHsv(rgb)
    return toRgb([(h + th - fh + 1) % 1, clamp(fs > 0.02 ? s * ts / fs : ts), clamp(fv > 0.02 ? v * tv / fv : tv)])
  }
}

export const cosmeticLookKey = (look: CosmeticLook | undefined) => JSON.stringify(look ?? {})
