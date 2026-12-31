// Mesmos prefixos pessoais, separadores e dígito de controlo de nifrs-core/src/nif.rs.
function personal(token: string) {
  const digits = token.replace(/\D/g, '')
  if (!/^(?:[1238]|45|7[^12789])/.test(digits)) return false
  let sum = 0
  for (let i = 0; i < 8; i++) sum += Number(digits[i]) * (9 - i)
  const check = 11 - (sum % 11)
  return (check >= 10 ? 0 : check) === Number(digits[8])
}
export function publicText(text: string) {
  const candidates = /(?<!\d)\d(?:[ .\u00a0\u2000-\u200a\u2010-\u2014\u202f-]?\d){8}(?!\d)/gu
  let result = ''
  let copied = 0
  for (let m; (m = candidates.exec(text));) {
    const [token] = m
    if (personal(token)) {
      result += text.slice(copied, m.index) + '[NIF-RGPD]'
      copied = candidates.lastIndex
      // Um número anterior pode ocupar parte do NIF. Tentar de novo no grupo seguinte.
    } else candidates.lastIndex = m.index + /^\d+/.exec(token)![0].length
  }
  return copied ? result + text.slice(copied) : text
}

// Preparar uma vez por pesquisa em vez de normalizar cada descrição da base.
export function matcher(text: string) {
  const variants: Record<string, string> = {
    a: '[aáàâãä]',
    c: '[cç]',
    e: '[eéèêë]',
    i: '[iíìîï]',
    o: '[oóòôõö]',
    u: '[uúùûü]',
  }
  const literal = text
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
    .replace(/[aceiou]/g, (c) => variants[c])
  const pattern = new RegExp(literal, 'iu')
  const numeric = /\d/.test(text)
  return (value: string) => pattern.test(value) && (!numeric || pattern.test(publicText(value)))
}
