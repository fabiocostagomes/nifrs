import type { Palette } from './types'

const channels = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16))
function luminance(hex: string) {
  const [r, g, b] = channels(hex)
    .map((n) => n / 255)
    .map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}
export function contrast(a: string, b: string) {
  const x = luminance(a),
    y = luminance(b)
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)
}

// Só passam cores sólidas. Nunca interpretar CSS ou comandos do tema.
export function parsePalette(raw: string, slug: string): Palette | null {
  const colors: Record<string, string> = {}
  for (const row of raw.split(/\r?\n/)) {
    const match =
      /^\s*(background|foreground|accent|blue|cyan|green|color4)\s*=\s*["'](#[0-9a-f]{6})["']\s*(?:#.*)?$/i.exec(
        row,
      )
    if (match) colors[match[1].toLowerCase()] = match[2]
  }
  const { background: bg, foreground: fg } = colors
  if (!bg || !fg || contrast(bg, fg) < 5) return null
  const accent =
    [colors.accent, colors.blue, colors.color4, colors.cyan, colors.green].find(
      (c) => c && contrast(c, bg) >= 4.5,
    ) || fg
  const name = slug
    .trim()
    .replace(/[-_]+/g, ' ')
    .replace(/\b\w/g, (x) => x.toUpperCase())
    .slice(0, 40)
  return { bg, fg, accent, dark: luminance(bg) < luminance(fg), name }
}
