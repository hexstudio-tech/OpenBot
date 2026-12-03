import { useSyncExternalStore } from 'react'
import { api } from './lib'

/** Colours of one mode. Everything else on screen derives from these. */
export type Palette = { desk: string; paper: string; ink: string; muted: string; line: string; carbon: string; slip: string }
export type Mode = 'light' | 'dark'
type Theme = { name: string; light: Palette; dark: Palette; radius: number; font: Prefs['font'] }

const yellow = { light: '#ffe066', dark: '#f3d35b' }
const theme = (name: string, light: Omit<Palette, 'slip'>, dark: Omit<Palette, 'slip'>, radius = 6, font: Prefs['font'] = 'atkinson'): Theme => ({
  name, radius, font, light: { ...light, slip: yellow.light }, dark: { ...dark, slip: yellow.dark },
})

export const themes: Record<string, Theme> = {
  carbone: theme('Carta carbone',
    { desk: '#e8ebf2', paper: '#fbfcfe', ink: '#1a2140', muted: '#525b7a', line: '#c9cfde', carbon: '#2a3a9b' },
    { desk: '#12162a', paper: '#1b2039', ink: '#e8ebf7', muted: '#b4bcd9', line: '#363e61', carbon: '#a9b7ff' }),
  bosco: theme('Bosco',
    { desk: '#e6ece4', paper: '#fafcf8', ink: '#17261b', muted: '#4b5c4f', line: '#c4d0c3', carbon: '#1d5c38' },
    { desk: '#0f1a13', paper: '#17251b', ink: '#e4efe5', muted: '#aec2b2', line: '#33483a', carbon: '#8fd6a6' }, 10),
  mare: theme('Mare',
    { desk: '#e1eef0', paper: '#f9fdfd', ink: '#0c2a33', muted: '#436069', line: '#bcd3d8', carbon: '#00607a' },
    { desk: '#08191f', paper: '#0f252d', ink: '#def1f5', muted: '#a3c1c9', line: '#274650', carbon: '#74d3ea' }, 14),
  vinaccia: theme('Vinaccia',
    { desk: '#efe7ec', paper: '#fefbfd', ink: '#331627', muted: '#6b4b5d', line: '#d8c6d0', carbon: '#8a1f55' },
    { desk: '#1d0f18', paper: '#2a1823', ink: '#f6e6ef', muted: '#cdb0c0', line: '#4d3142', carbon: '#ff9fcb' }, 8),
  grafite: theme('Grafite',
    { desk: '#ededed', paper: '#ffffff', ink: '#191919', muted: '#565656', line: '#cfcfcf', carbon: '#191919' },
    { desk: '#161616', paper: '#212121', ink: '#ededed', muted: '#b8b8b8', line: '#3d3d3d', carbon: '#ededed' }, 4, 'system'),
  terminale: theme('Terminale',
    { desk: '#eceee6', paper: '#f8f9f4', ink: '#10240f', muted: '#46573f', line: '#c5ccb9', carbon: '#155c12' },
    { desk: '#060b06', paper: '#0d150d', ink: '#c6f5c0', muted: '#8fc088', line: '#254224', carbon: '#5ff05a' }, 0, 'mono'),
  contrasto: theme('Alto contrasto',
    { desk: '#ffffff', paper: '#ffffff', ink: '#000000', muted: '#262626', line: '#000000', carbon: '#0000c8' },
    { desk: '#000000', paper: '#000000', ink: '#ffffff', muted: '#e0e0e0', line: '#ffffff', carbon: '#8cd2ff' }, 2),
}

export const fonts = {
  atkinson: ['Atkinson Hyperlegible', "'Atkinson Hyperlegible Next Variable', system-ui, sans-serif"],
  system: ['Del dispositivo', 'system-ui, sans-serif'],
  serif: ['Con grazie', "ui-serif, 'Iowan Old Style', Georgia, serif"],
  mono: ['A larghezza fissa', "ui-monospace, 'Cascadia Code', 'SF Mono', Menlo, Consolas, monospace"],
} as const
export const widths = { narrow: ['Stretta', '34rem'], normal: ['Media', '42rem'], wide: ['Larga', '60rem'], full: ['Tutta la finestra', '200rem'] } as const
export const densities = { compact: ['Compatta', 0.215], normal: ['Comoda', 0.25], airy: ['Ampia', 0.29] } as const

/** Those that the reading voices know. */
export const languages = 'ar bg cs da de el en es et fi fr hi hr hu id it ja ko lt lv nl pl pt ro ru sk sl sv tr uk vi'.split(' ')

export type SectionId = 'incarichi' | 'automazioni' | 'account' | 'impostazioni'
export type BlockId = 'new' | 'actions' | 'shortcuts' | 'recent' | 'next'
export type Placed<T> = { id: T; on: boolean }

export type Prefs = {
  name: string
  instructions: string
  steps: number
  mode: 'auto' | Mode
  theme: string
  /** Changes to the theme's colours. */
  colors: Record<Mode, Partial<Palette>>
  font: keyof typeof fonts
  size: number
  density: keyof typeof densities
  radius: number
  width: keyof typeof widths
  motion: 'auto' | 'off'
  /** Name of an uploaded photo, and how much the desk covers it. */
  wallpaper: string
  veil: number
  nav: 'left' | 'right' | 'top'
  navPhone: 'bottom' | 'top'
  navIcons: boolean
  sideWidth: number
  recent: boolean
  sections: Placed<SectionId>[]
  home: Placed<BlockId>[]
  shortcuts: string[]
  enter: 'auto' | 'send' | 'newline'
  /** One of the ten voices, its speed, the language it reads and when it starts alone. */
  voice: number
  voiceSpeed: number
  voiceLang: string
  readAloud: 'never' | 'dictated' | 'always'
  css: string
}

export const defaults: Prefs = {
  name: 'RustDot', instructions: '', steps: 25,
  mode: 'auto', theme: 'carbone', colors: { light: {}, dark: {} },
  font: 'atkinson', size: 16, density: 'normal', radius: 6, width: 'normal', motion: 'auto', wallpaper: '', veil: 90,
  nav: 'left', navPhone: 'bottom', navIcons: false, sideWidth: 17, recent: true,
  sections: [{ id: 'incarichi', on: true }, { id: 'automazioni', on: true }, { id: 'account', on: true }, { id: 'impostazioni', on: true }],
  home: [{ id: 'new', on: true }, { id: 'actions', on: true }, { id: 'shortcuts', on: true }, { id: 'next', on: false }, { id: 'recent', on: true }],
  shortcuts: [], enter: 'auto', css: '',
  voice: 0, voiceSpeed: 1, voiceLang: 'it', readAloud: 'never',
}

const isColor = (c: unknown): c is string => typeof c === 'string' && /^#[0-9a-f]{6}$/i.test(c)
const clamp = (n: unknown, min: number, max: number, other: number) => (typeof n === 'number' && isFinite(n) ? Math.min(max, Math.max(min, n)) : other)
const among = <T extends string>(value: unknown, options: readonly T[], other: T) => (options.includes(value as T) ? (value as T) : other)
const string = (value: unknown, max: number) => (typeof value === 'string' ? value.slice(0, max) : '')

/** Anything missing or wrong becomes the default: profiles come from files and other versions. */
export function clean(raw: unknown): Prefs {
  const r = (raw && typeof raw === 'object' ? raw : {}) as Record<string, any>
  const d = defaults
  const palette = (p: any) => Object.fromEntries(Object.entries(p ?? {}).filter(([k, v]) => k in themes.carbone.light && isColor(v)))
  const placed = <T extends string>(list: any, all: Placed<T>[]) => {
    const known: Placed<T>[] = (Array.isArray(list) ? list : []).filter((x, i, l) => all.some((a) => a.id === x?.id) && l.findIndex((y) => y?.id === x.id) === i)
    return [...known.map((x) => ({ id: x.id, on: x.on !== false })), ...all.filter((a) => !known.some((k) => k.id === a.id))]
  }
  return {
    name: string(r.name, 30).trim() || d.name,
    instructions: string(r.instructions, 4000),
    steps: clamp(r.steps, 5, 200, d.steps),
    mode: among(r.mode, ['auto', 'light', 'dark'], d.mode),
    theme: among(r.theme, Object.keys(themes), d.theme),
    colors: { light: palette(r.colors?.light), dark: palette(r.colors?.dark) },
    font: among(r.font, Object.keys(fonts) as (keyof typeof fonts)[], d.font),
    size: clamp(r.size, 13, 24, d.size),
    density: among(r.density, Object.keys(densities) as (keyof typeof densities)[], d.density),
    radius: clamp(r.radius, 0, 20, d.radius),
    width: among(r.width, Object.keys(widths) as (keyof typeof widths)[], d.width),
    motion: among(r.motion, ['auto', 'off'], d.motion),
    wallpaper: /^[0-9a-f]{32}\.jpg$/.test(r.wallpaper) ? r.wallpaper : '',
    veil: clamp(r.veil, 70, 98, d.veil),
    nav: among(r.nav, ['left', 'right', 'top'], d.nav),
    navPhone: among(r.navPhone, ['bottom', 'top'], d.navPhone),
    navIcons: r.navIcons === true,
    sideWidth: clamp(r.sideWidth, 13, 26, d.sideWidth),
    recent: r.recent !== false,
    // without settings there would be no way back
    sections: placed(r.sections, d.sections).map((s) => (s.id === 'impostazioni' ? { ...s, on: true } : s)),
    home: placed(r.home, d.home),
    shortcuts: (Array.isArray(r.shortcuts) ? r.shortcuts : []).map((s: unknown) => string(s, 2000)).filter((s: string) => s.trim()).slice(0, 20),
    enter: among(r.enter, ['auto', 'send', 'newline'], d.enter),
    css: string(r.css, 40_000),
    voice: Math.round(clamp(r.voice, 0, 9, d.voice)),
    voiceSpeed: clamp(r.voiceSpeed, 0.5, 2, d.voiceSpeed),
    voiceLang: among(r.voiceLang, languages, d.voiceLang),
    readAloud: among(r.readAloud, ['never', 'dictated', 'always'], d.readAloud),
  }
}

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16))
const luminance = (c: number[]) => {
  const [r, g, b] = c.map((v) => v / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}
/** WCAG 2 contrast, from 1 to 21. */
export function contrast(a: string | number[], b: string | number[]) {
  const [x, y] = [a, b].map((c) => luminance(typeof c === 'string' ? rgb(c) : c)).sort((m, n) => n - m)
  return (x + 0.05) / (y + 0.05)
}
const readable = (on: string, dark: string, light: string) => (contrast(dark, on) >= contrast(light, on) ? dark : light)

export const SLIP_INK = '#211c05'
export const systemMode = matchMedia('(prefers-color-scheme: dark)')
export const currentMode = (p: Prefs): Mode => (p.mode === 'auto' ? (systemMode.matches ? 'dark' : 'light') : p.mode)
export const paletteOf = (p: Prefs, mode: Mode): Palette => ({ ...themes[p.theme][mode], ...p.colors[mode] })

/** Pairs of colours that carry text, with too little contrast to be read comfortably. */
export function problems(p: Prefs, mode: Mode) {
  const c = paletteOf(p, mode)
  // through the veil the photo can be anything, so the worst case counts
  const hole = p.wallpaper ? 1 - p.veil / 100 : 0
  const desks = [0, 255].map((v) => rgb(c.desk).map((d) => d * (1 - hole) + v * hole))
  const worst = (text: string) => Math.min(...desks.map((desk) => contrast(text, desk)), contrast(text, c.paper))
  return ([
    ['Testo', worst(c.ink)], ['Testo secondario', worst(c.muted)], ['Pulsanti e link', worst(c.carbon)], ['Richieste', contrast(SLIP_INK, c.slip)],
  ] as const).filter(([, ratio]) => ratio < 4.5)
}

const sheet = new CSSStyleSheet()
document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet]
/** An address with ?base ignores every choice: the way out of a look that cannot be used. */
export const safeMode = new URLSearchParams(location.search).has('base')

function apply(chosen: Prefs) {
  const p = safeMode ? { ...defaults, name: chosen.name } : chosen
  const mode = currentMode(p)
  const c = paletteOf(p, mode)
  const root = document.documentElement
  const set = (name: string, value: string) => root.style.setProperty(name, value)
  for (const [name, value] of Object.entries(c)) set(`--color-${name}`, value)
  set('--color-on-carbon', readable(c.carbon, '#12162a', '#ffffff'))
  set('--color-danger', mode === 'dark' ? '#ff9f95' : '#a8231b')
  set('--color-done', mode === 'dark' ? '#82d4a8' : '#1c6844')
  set('color-scheme', mode)
  set('--font-sans', fonts[p.font][1])
  set('font-size', `${(p.size / 16) * 100}%`) // the size chosen in the browser still counts
  set('--density', `${densities[p.density][1]}rem`)
  set('--spacing', 'var(--density)')
  set('--container-2xl', widths[p.width][1])
  set('--side', p.navIcons ? '5rem' : `${p.sideWidth}rem`)
  for (const [name, factor] of [['xs', 1 / 3], ['sm', 2 / 3], ['md', 1], ['lg', 4 / 3], ['xl', 2]] as const) set(`--radius-${name}`, `${p.radius * factor}px`)
  set('--wallpaper', p.wallpaper ? `url(/media/${p.wallpaper})` : 'none')
  set('--wallpaper-opacity', String(1 - p.veil / 100))
  root.dataset.motion = p.motion
  document.querySelectorAll('meta[name=theme-color]').forEach((m) => m.setAttribute('content', c.desk))
  sheet.replaceSync(p.css)
}

// the copy in the browser avoids a flash of the default look, and covers the login page
const CACHE = 'aspetto'
const read = () => {
  try {
    return clean(JSON.parse(localStorage.getItem(CACHE) ?? '{}'))
  } catch {
    return defaults
  }
}
let current = read()
const watchers = new Set<() => void>()

function use(next: Prefs) {
  current = next
  localStorage.setItem(CACHE, JSON.stringify(next))
  apply(next)
  watchers.forEach((w) => w())
}
apply(current)
systemMode.addEventListener('change', () => apply(current))

export const usePrefs = () => useSyncExternalStore((w) => (watchers.add(w), () => void watchers.delete(w)), () => current)

let timer = 0
let saving = false
const status = new Set<(text: string) => void>()
/** Follows "Salvato" and its problems. */
export const onSaved = (f: (text: string) => void) => (status.add(f), () => void status.delete(f))

/** Shows a change at once, and saves it for every device when the changes pause. */
export function setPrefs(change: Partial<Prefs>) {
  use(clean({ ...current, ...change }))
  clearTimeout(timer)
  saving = true
  status.forEach((f) => f('Salvo…'))
  timer = window.setTimeout(async () => {
    const sent = current
    const done = await api('PUT', '/api/prefs', sent).then(() => 'Salvato', (e) => `Non salvato: ${e.message}`)
    if (sent !== current) return // a newer change is on its way
    saving = false
    status.forEach((f) => f(done))
  }, 500)
}

/** What was chosen on another device. */
export async function loadPrefs() {
  if (saving) return
  const next = clean(await api('GET', '/api/prefs'))
  if (!saving && JSON.stringify(next) !== JSON.stringify(current)) use(next)
}
