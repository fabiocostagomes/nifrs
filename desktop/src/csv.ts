export function csvCell(raw: string | null) {
  if (raw === null) return '""'
  if (typeof raw !== 'string') throw new Error('Campo inválido.')
  // Impedir a interpretação de texto da fonte como fórmula numa folha de cálculo.
  const text = raw.replace(/[\x00-\x1f]/g, ' ').replaceAll('"', '""')
  return '"' + (/^\s*[=+@-]/.test(text) ? "'" : '') + text + '"'
}
