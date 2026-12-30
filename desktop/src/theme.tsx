import { useEffect, useLayoutEffect, useState, useSyncExternalStore } from 'react'
import { Check, Monitor, Moon, Palette as Paint, Settings, Sun } from 'lucide-react'
import type { Palette } from './types'

const { linux } = window.nifrs
const modes = {
  ...(linux ? { omarchy: { title: 'Omarchy', icon: Paint } } : {}),
  system: { title: 'Sistema', icon: Monitor },
  light: { title: 'Claro', icon: Sun },
  dark: { title: 'Escuro', icon: Moon },
}
const shortcut = navigator.platform.startsWith('Mac') ? '⌘,' : 'Ctrl+,'

const scheme = matchMedia('(prefers-color-scheme: dark)')
function watchScheme(refresh: () => void) {
  scheme.addEventListener('change', refresh)
  return () => scheme.removeEventListener('change', refresh)
}

function useOmarchy(follow: boolean) {
  const [palette, setPalette] = useState<Palette | null>(null)
  useEffect(() => {
    if (!linux) return
    let generation = 0
    const refresh = async () => {
      const current = ++generation
      const next = await window.nifrs.palette().catch(() => null)
      if (current === generation) {
        setPalette((old) =>
          old?.bg === next?.bg &&
          old?.fg === next?.fg &&
          old?.accent === next?.accent &&
          old?.name === next?.name
            ? old
            : next,
        )
      }
    }
    void refresh()
    const timer = follow ? setInterval(refresh, 30000) : undefined
    window.addEventListener('focus', refresh)
    return () => {
      ++generation
      window.removeEventListener('focus', refresh)
      clearInterval(timer)
    }
  }, [follow])
  return palette
}

export function useAppearance() {
  const [preference, setPreference] = useState(() => {
    const stored = localStorage.getItem('appearance')
    return stored && Object.hasOwn(modes, stored) ? stored : linux ? 'omarchy' : 'system'
  })
  const systemDark = useSyncExternalStore(watchScheme, () => scheme.matches)
  const palette = useOmarchy(preference === 'omarchy')
  // Se a paleta desaparecer durante uma troca de tema, preservar a preferência.
  const mode = preference === 'omarchy' && !palette ? 'system' : preference
  const colors = mode === 'omarchy' ? palette : null
  const dark = colors?.dark ?? (mode === 'system' ? systemDark : mode === 'dark')
  useLayoutEffect(() => {
    const root = document.documentElement
    root.dataset.theme = dark ? 'dark' : 'light'
    for (const key of ['fg', 'bg', 'accent'] as const) {
      if (colors) root.style.setProperty('--' + key, colors[key])
      else root.style.removeProperty('--' + key)
    }
  }, [colors, dark])
  function choose(key: string) {
    localStorage.setItem('appearance', key)
    setPreference(key)
  }
  return { mode, choose, palette, systemDark }
}

export function ThemeMenu({ mode, choose, palette, systemDark }: ReturnType<typeof useAppearance>) {
  return (
    <>
      <button
        className="settings-button icon"
        aria-label="Definições"
        title={'Definições (' + shortcut + ')'}
        aria-haspopup="menu"
        popoverTarget="theme-menu"
      >
        <Settings size={15} />
      </button>
      <div
        id="theme-menu"
        popover="auto"
        role="menu"
        aria-labelledby="theme-heading"
        onToggle={(e) => {
          if (e.newState === 'open')
            e.currentTarget.querySelector<HTMLButtonElement>('[aria-checked=true]')?.focus()
        }}
        onKeyDown={(e) => {
          if (e.key === 'Tab') {
            e.currentTarget.hidePopover()
            return
          }
          const items = [...e.currentTarget.querySelectorAll('button')]
          const i = items.findIndex((b) => b === document.activeElement)
          const next = { ArrowUp: i - 1, ArrowDown: i + 1, Home: 0, End: items.length - 1 }
          if (!Object.hasOwn(next, e.key)) return
          e.preventDefault()
          items[(next[e.key as keyof typeof next] + items.length) % items.length].focus()
        }}
      >
        <div id="theme-heading">Cores da aplicação</div>
        {Object.entries(modes)
          .filter(([key]) => key !== 'omarchy' || palette)
          .map(([key, { title, icon: Icon }]) => (
            <button
              key={key}
              role="menuitemradio"
              aria-label={title}
              aria-checked={key === mode}
              tabIndex={-1}
              onClick={(event) => {
                choose(key)
                event.currentTarget.closest<HTMLElement>('[popover]')?.hidePopover()
              }}
            >
              <Icon size={15} />
              {title}
              {key === 'omarchy' && palette?.name && (
                <small title={palette.name}>{palette.name}</small>
              )}
              {key === 'system' && <small>{systemDark ? 'Escuro' : 'Claro'}</small>}
              {key === mode && <Check size={15} />}
            </button>
          ))}
      </div>
    </>
  )
}
