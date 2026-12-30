import { packager } from '@electron/packager'
import { access, copyFile, cp, mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'

const binary = resolve('../target/release', process.platform === 'win32' ? 'nifrs.exe' : 'nifrs')
await access(binary)
const stage = '.local/package'
await rm(stage, { force: true, recursive: true })
await mkdir(join(stage, 'licenses'), { recursive: true })
const { name, version, main, devDependencies } = JSON.parse(await readFile('package.json', 'utf8'))
await writeFile(join(stage, 'package.json'), JSON.stringify({ name, version, main, private: true }))
await cp('dist', join(stage, 'dist'), { recursive: true })
for (const lib of [
  'react',
  'react-dom',
  'scheduler',
  '@fontsource-variable/jetbrains-mono',
  'lucide-react',
]) {
  await copyFile(
    join('node_modules', lib, 'LICENSE'),
    join(stage, 'licenses', lib.replace('/', '-') + '.txt'),
  )
}
for (const license of ['LICENSE-APACHE', 'LICENSE-MIT']) {
  await copyFile(join('..', license), join(stage, 'licenses', license))
}
// O executável Rust tem de ficar fora do ASAR. A base pertence ao utilizador.
const output = await packager({
  dir: stage,
  out: 'release',
  appBundleId: 'pt.nifrs.desktop',
  name: 'nifrs',
  executableName: process.platform === 'darwin' ? 'nifrs' : 'nifrs-desktop',
  electronVersion: devDependencies.electron,
  asar: true,
  extraResource: [binary],
  prune: false,
  overwrite: true,
})
console.log(output.join('\n'))
