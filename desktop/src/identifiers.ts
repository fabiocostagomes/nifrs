// Canonizar apenas a apresentação. A validação e decisão de admitir um NIF
// pertencem ao motor Rust que constrói e lê a base pública.
export function asNif(value: string) {
  const digits = value
    .trim()
    .replace(/^pt/i, '')
    .replace(/[\s.\-‐‑–—]/g, '')
  return /^\d{9}$/.test(digits) ? digits : undefined
}
