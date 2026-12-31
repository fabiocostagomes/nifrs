import { spawnSync } from 'node:child_process'
import { access, constants } from 'node:fs/promises'
import { resolve } from 'node:path'

// Executar as provas em série para limitar o espaço ocupado pelas cópias
// temporárias de SQLite. Nenhuma prova deve escolher uma base por omissão.
const env = { ...process.env }
if (!env.NIFRS_DB) throw new Error('Define NIFRS_DB com uma base que inclua o plano.')
for (const key of ['NIFRS_DB', 'NIFRS_OLD_DB']) {
  if (!env[key]) continue
  env[key] = resolve(env[key])
  await access(env[key], constants.R_OK)
}
const path = process.argv[2] || (process.platform === 'linux' ? './abrir' : null)
if (!path) throw new Error('Indica o caminho para o executável da aplicação.')
const executable = resolve(path)
await access(executable, constants.X_OK)
if (!env.NIFRS_OLD_DB)
  console.log('Sem NIFRS_OLD_DB. A troca para uma edição anterior ficará por testar.')
for (const test of [
  'smoke',
  'desktop',
  'saved',
  'crossings',
  'books',
  'operations',
  'quick',
  'changes',
  'groups',
  'comparison',
  'pairs',
  'proposals',
]) {
  console.log('A testar · ' + test)
  const result = spawnSync(process.execPath, ['tests/' + test + '.mjs', executable], {
    env,
    stdio: 'inherit',
  })
  if (result.error) throw result.error
  if (result.status !== 0) process.exit(result.status ?? 1)
}
