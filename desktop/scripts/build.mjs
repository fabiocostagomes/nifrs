import { build } from 'esbuild'
import { cp, rm } from 'node:fs/promises'

// O pacote copia dist por inteiro, incluindo as fontes com nomes gerados pelo esbuild.
await rm(new URL('../dist/', import.meta.url), { recursive: true, force: true })
await build({
  entryPoints: ['src/main.ts', 'src/preload.ts', 'src/local-reader.ts'],
  bundle: true,
  external: ['electron'],
  platform: 'node',
  format: 'cjs',
  target: 'node24',
  outdir: 'dist',
  outExtension: { '.js': '.cjs' },
})
await build({
  entryPoints: ['src/app.tsx', 'src/style.css'],
  bundle: true,
  platform: 'browser',
  minify: true,
  target: 'chrome140',
  outdir: 'dist',
  loader: { '.woff2': 'file' },
  define: { 'process.env.NODE_ENV': '"production"' },
})
await cp('src/index.html', 'dist/index.html')
