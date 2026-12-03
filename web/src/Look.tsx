import { ArrowDown, ArrowUp, RotateCcw } from 'lucide-react'
import { type ReactNode, useEffect, useRef, useState } from 'react'
import { uploadPhoto } from './Composer'
import { useAction } from './lib'
import {
  clean, currentMode, defaults, densities, fonts, type Mode, onSaved, type Palette, paletteOf, type Placed, type Prefs, problems, safeMode, setPrefs, SLIP_INK, themes, usePrefs, widths,
} from './prefs'
import { Button, Choice, Field, input, link, More, Page, Panel, Problem, Slider, Toggle } from './ui'

const back = { href: '#/impostazioni', name: 'Impostazioni' }
const named = <T extends string>(options: Record<T, readonly [string, unknown]>) => (Object.keys(options) as T[]).map((k) => [k, options[k][0]] as const)

export function Saved() {
  const [text, setText] = useState('Ogni modifica si vede subito e vale su tutti i dispositivi.')
  useEffect(() => onSaved(setText), [])
  return (
    <p role="status" className="sticky top-(--bar) z-10 -mx-4 bg-desk px-4 py-2 text-sm text-muted">
      {safeMode ? 'Aspetto di base: le tue scelte sono salvate ma non applicate finché l’indirizzo contiene «?base».' : text}
    </p>
  )
}

/** A small RustDot painted with the theme, since names of colours say little. */
function Preview({ colors, radius }: { colors: Palette; radius: number }) {
  return (
    <span aria-hidden className="flex h-20 w-full overflow-hidden border" style={{ background: colors.desk, borderColor: colors.line, borderRadius: radius }}>
      <span className="w-1/4 border-r p-1.5" style={{ borderColor: colors.line }}>
        <span className="block h-1.5 w-full rounded-full" style={{ background: colors.ink }} />
        <span className="mt-1.5 block h-1.5 w-2/3 rounded-full" style={{ background: colors.muted }} />
      </span>
      <span className="flex grow flex-col gap-1.5 p-2">
        <span className="ml-auto h-3 w-1/2" style={{ background: colors.carbon, borderRadius: radius / 2 }} />
        <span className="h-1.5 w-4/5 rounded-full" style={{ background: colors.ink }} />
        <span className="mt-auto flex h-6 items-center px-1.5" style={{ background: colors.slip, borderRadius: radius / 3 }}>
          <span className="h-1.5 w-1/3 rounded-full" style={{ background: SLIP_INK }} />
        </span>
      </span>
    </span>
  )
}

const colorNames: Record<keyof Palette, string> = {
  desk: 'Sfondo', paper: 'Riquadri', ink: 'Testo', muted: 'Testo secondario', line: 'Bordi', carbon: 'Pulsanti e link', slip: 'Richieste da approvare',
}

function Colors({ prefs, mode }: { prefs: Prefs; mode: Mode }) {
  const colors = paletteOf(prefs, mode)
  const own = prefs.colors[mode]
  const change = (next: Partial<Palette>) => setPrefs({ colors: { ...prefs.colors, [mode]: next } })
  return (
    <More title={mode === 'light' ? 'Colori del tema chiaro' : 'Colori del tema scuro'} note={Object.keys(own).length ? `Modificati: ${Object.keys(own).length}` : 'Del tema'}>
      {(Object.keys(colorNames) as (keyof Palette)[]).map((key) => (
        <div key={key} className="flex min-h-12 items-center gap-3">
          <label htmlFor={`${mode}-${key}`} className="grow">{colorNames[key]}</label>
          {own[key] && (
            <Button look="quiet" className="px-3!" aria-label={`Ripristina il colore: ${colorNames[key]}`} onClick={() => change(Object.fromEntries(Object.entries(own).filter(([k]) => k !== key)))}>
              <RotateCcw className="size-4" aria-hidden />
            </Button>
          )}
          <code className="text-sm text-muted">{colors[key]}</code>
          <input id={`${mode}-${key}`} type="color" className="h-11 w-14 shrink-0 cursor-pointer" value={colors[key]} onChange={(e) => change({ ...own, [key]: e.target.value })} />
        </div>
      ))}
    </More>
  )
}

function Wallpaper({ prefs }: { prefs: Prefs }) {
  const file = useRef<HTMLInputElement>(null)
  const { busy, error, run } = useAction()
  return (
    <div className="space-y-3 border-t border-line pt-4">
      <p className="font-semibold">Immagine di sfondo</p>
      <input ref={file} type="file" accept="image/*" hidden onChange={(e) => {
        const chosen = e.target.files?.[0]
        e.target.value = ''
        if (chosen) void run(async () => setPrefs({ wallpaper: await uploadPhoto(chosen) }))
      }} />
      <div className="flex flex-wrap gap-2">
        <Button busy={busy} onClick={() => file.current?.click()}>{prefs.wallpaper ? 'Cambia immagine' : 'Scegli un’immagine'}</Button>
        {prefs.wallpaper && <Button look="danger" onClick={() => setPrefs({ wallpaper: '' })}>Togli</Button>}
      </div>
      {prefs.wallpaper && <Slider label="Velo sopra l’immagine" shown={`${prefs.veil}%`} min={70} max={98} step={1} value={prefs.veil} onChange={(veil) => setPrefs({ veil })} />}
      <Problem>{error}</Problem>
    </div>
  )
}

export function Look() {
  const prefs = usePrefs()
  const mode = currentMode(prefs)
  return (
    <Page title="Aspetto" back={back}>
      <Saved />
      <Panel title="Tema">
        <Choice label="Chiaro o scuro" value={prefs.mode} options={[['auto', 'Come il dispositivo'], ['light', 'Chiaro'], ['dark', 'Scuro']]} onChange={(mode) => setPrefs({ mode })} />
        <fieldset>
          <legend className="mb-1 font-semibold">Tema</legend>
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
            {Object.entries(themes).map(([id, t]) => (
              <label key={id} className="cursor-pointer rounded-lg border-2 border-transparent p-1.5 has-checked:border-carbon has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-carbon">
                {/* a theme also brings its shape and font, which can then be changed */}
                <input type="radio" name="tema" className="sr-only" checked={prefs.theme === id} onChange={() => setPrefs({ theme: id, colors: defaults.colors, radius: t.radius, font: t.font })} />
                <Preview colors={t[mode]} radius={t.radius} />
                <span className="mt-1 block text-center">{t.name}</span>
              </label>
            ))}
          </div>
        </fieldset>
        <div>
          <Colors prefs={prefs} mode="light" />
          <Colors prefs={prefs} mode="dark" />
        </div>
        {(['light', 'dark'] as const).map((m) => {
          const low = problems(prefs, m)
          return low.length > 0 && (
            <p key={m} role="status" className="rounded-md border border-danger p-3 text-sm">
              <strong>Nel tema {m === 'light' ? 'chiaro' : 'scuro'} alcuni testi si leggono male.</strong> {low.map(([name, ratio]) => `${name}: ${ratio.toFixed(1)}`).join(', ')}. Il contrasto dovrebbe essere almeno 4,5.
            </p>
          )
        })}
        <Wallpaper prefs={prefs} />
      </Panel>
      <Panel title="Testo e forma">
        <Choice label="Carattere" value={prefs.font} options={named(fonts)} onChange={(font) => setPrefs({ font })} />
        <Slider label="Dimensione del testo" shown={`${prefs.size} px`} min={13} max={24} step={1} value={prefs.size} onChange={(size) => setPrefs({ size })} />
        <Slider label="Angoli" shown={prefs.radius === 0 ? 'Squadrati' : `${prefs.radius} px`} min={0} max={20} step={1} value={prefs.radius} onChange={(radius) => setPrefs({ radius })} />
        <Choice label="Spaziatura" hint="Sugli schermi da toccare i pulsanti non diventano mai più piccoli di un dito." value={prefs.density} options={named(densities)} onChange={(density) => setPrefs({ density })} />
        <Toggle label="Animazioni" hint="Se il dispositivo chiede meno movimento, sono già ridotte." checked={prefs.motion === 'auto'} onChange={(on) => setPrefs({ motion: on ? 'auto' : 'off' })} />
      </Panel>
      <Panel title="CSS personale">
        <Field label="Regole aggiuntive" hint={<>Per cambiare qualunque altra cosa. Se l’interfaccia diventa inutilizzabile, apri <a className={link} href="/?base#/impostazioni/aspetto">questo indirizzo</a>: ignora le tue scelte finché non le correggi.</>}>
          {(p) => <textarea {...p} spellCheck={false} className={`${input} min-h-32 font-mono text-sm!`} placeholder=".slip { rotate: -0.5deg }" value={prefs.css} onChange={(e) => setPrefs({ css: e.target.value })} />}
        </Field>
      </Panel>
      <Reset keys={['mode', 'theme', 'colors', 'font', 'size', 'density', 'radius', 'motion', 'wallpaper', 'veil', 'css']} what="l’aspetto" />
    </Page>
  )
}

export function Reset({ keys, what }: { keys: (keyof Prefs)[]; what: string }) {
  return (
    <Button className="self-start" onClick={() => {
      if (confirm(`Riportare ${what} alle impostazioni iniziali?`)) setPrefs(Object.fromEntries(keys.map((k) => [k, defaults[k]])))
    }}>Ripristina {what}</Button>
  )
}

/** What to show and in which order. Buttons instead of dragging, so every device and keyboard can. */
function Order<T extends string>({ label, list, names, fixed, onChange }: { label: string; list: Placed<T>[]; names: Record<T, string>; fixed?: T; onChange: (list: Placed<T>[]) => void }) {
  const move = (i: number, by: number) => {
    const next = [...list]
    next.splice(i + by, 0, ...next.splice(i, 1))
    onChange(next)
  }
  return (
    <fieldset>
      <legend className="mb-1 font-semibold">{label}</legend>
      <ul className="divide-y divide-line border-y border-line">
        {list.map((item, i) => (
          <li key={item.id} className="flex min-h-13 items-center gap-1">
            <label className="flex min-h-11 min-w-0 grow items-center gap-3 wrap-anywhere">
              <input type="checkbox" className="size-5 shrink-0 accent-carbon" checked={item.on} disabled={item.id === fixed} onChange={(e) => onChange(list.map((x) => (x === item ? { ...x, on: e.target.checked } : x)))} />
              {names[item.id]}
            </label>
            <Button look="quiet" className="w-10 px-0!" aria-label={`Sposta su: ${names[item.id]}`} disabled={i === 0} onClick={() => move(i, -1)}><ArrowUp className="size-5" aria-hidden /></Button>
            <Button look="quiet" className="w-10 px-0!" aria-label={`Sposta giù: ${names[item.id]}`} disabled={i === list.length - 1} onClick={() => move(i, 1)}><ArrowDown className="size-5" aria-hidden /></Button>
          </li>
        ))}
      </ul>
    </fieldset>
  )
}

export function Layout() {
  const prefs = usePrefs()
  const [text, setText] = useState('')
  return (
    <Page title="Disposizione" back={back}>
      <Saved />
      <Panel title="Menu">
        <Choice label="Sul computer" value={prefs.nav} options={[['left', 'A sinistra'], ['right', 'A destra'], ['top', 'In alto']]} onChange={(nav) => setPrefs({ nav })} />
        <Choice label="Sul telefono" value={prefs.navPhone} options={[['bottom', 'In basso'], ['top', 'In alto']]} onChange={(navPhone) => setPrefs({ navPhone })} />
        {prefs.nav !== 'top' && (
          <>
            <Toggle label="Solo icone" hint="Sul computer, per lasciare più spazio al contenuto." checked={prefs.navIcons} onChange={(navIcons) => setPrefs({ navIcons })} />
            {!prefs.navIcons && (
              <>
                <Slider label="Larghezza" shown={`${prefs.sideWidth}`} min={13} max={26} step={1} value={prefs.sideWidth} onChange={(sideWidth) => setPrefs({ sideWidth })} />
                <Toggle label="Incarichi recenti nel menu" checked={prefs.recent} onChange={(recent) => setPrefs({ recent })} />
              </>
            )}
          </>
        )}
        <Order label="Voci" list={prefs.sections} fixed="impostazioni" names={{ incarichi: 'Incarichi', automazioni: 'Automazioni', account: 'Strumenti', impostazioni: 'Impostazioni' }} onChange={(sections) => setPrefs({ sections })} />
      </Panel>
      <Panel title="Pagina iniziale">
        <p className="text-muted">Le richieste da approvare restano sempre per prime.</p>
        <Order label="Cosa mostrare" list={prefs.home} names={{ new: 'Nuovo incarico', actions: 'Azioni pronte', shortcuts: 'Scorciatoie', next: 'Prossime automazioni', recent: 'Incarichi recenti' }} onChange={(home) => setPrefs({ home })} />
        <Choice label="Larghezza del contenuto" value={prefs.width} options={named(widths)} onChange={(width) => setPrefs({ width })} />
      </Panel>
      <Panel title="Scorciatoie">
        <p className="text-muted">Le richieste che fai spesso, pronte da toccare nella pagina iniziale.</p>
        {prefs.shortcuts.length > 0 && (
          <ul className="divide-y divide-line border-y border-line">
            {prefs.shortcuts.map((s, i) => (
              <li key={i} className="flex min-h-13 items-center gap-3">
                <span className="min-w-0 grow wrap-anywhere">{s}</span>
                <Button look="danger" aria-label={`Togli la scorciatoia: ${s}`} onClick={() => setPrefs({ shortcuts: prefs.shortcuts.filter((_, j) => j !== i) })}>Togli</Button>
              </li>
            ))}
          </ul>
        )}
        <form className="space-y-3" onSubmit={(e) => { e.preventDefault(); setPrefs({ shortcuts: [...prefs.shortcuts, text.trim()] }); setText('') }}>
          <Field label="Nuova scorciatoia">
            {(p) => <input {...p} required pattern=".*\S.*" maxLength={2000} className={input} placeholder="Riassumi le email non lette di oggi" value={text} onChange={(e) => setText(e.target.value)} />}
          </Field>
          <Button type="submit" disabled={prefs.shortcuts.length >= 20}>Aggiungi la scorciatoia</Button>
        </form>
      </Panel>
      <Panel title="Scrittura">
        <Choice label="Il tasto Invio" value={prefs.enter} options={[['auto', 'Invia, sul telefono va a capo'], ['send', 'Invia sempre'], ['newline', 'Va sempre a capo']]} hint="Ctrl+Invio invia in ogni caso." onChange={(enter) => setPrefs({ enter })} />
      </Panel>
      <Reset keys={['nav', 'navPhone', 'navIcons', 'sideWidth', 'recent', 'sections', 'home', 'shortcuts', 'width', 'enter']} what="la disposizione" />
    </Page>
  )
}

export function Assistant({ children }: { children: ReactNode }) {
  const prefs = usePrefs()
  return (
    <Page title="Assistente" back={back}>
      <Saved />
      <Panel title="Carattere">
        <Field label="Nome" hint="Compare nell’interfaccia, e l’assistente sa di chiamarsi così.">
          {(p) => <input {...p} className={input} maxLength={30} defaultValue={prefs.name} onBlur={(e) => setPrefs({ name: e.target.value })} />}
        </Field>
        <Field label="Come deve lavorare" hint="Vale per tutti gli incarichi. Le conferme restano quelle scelte nei permessi.">
          {(p) => <textarea {...p} maxLength={4000} className={`${input} field-sizing-content min-h-32`} placeholder={'Rispondi in modo molto breve.\nNelle email dai del lei e firma «Giulia».'} value={prefs.instructions} onChange={(e) => setPrefs({ instructions: e.target.value })} />}
        </Field>
        <Slider label="Passaggi prima di fermarsi" shown={`${prefs.steps}`} min={5} max={100} step={5} value={prefs.steps} onChange={(steps) => setPrefs({ steps })} />
      </Panel>
      {children}
      <Reset keys={['name', 'instructions', 'steps']} what="l’assistente" />
    </Page>
  )
}

/** Moves every choice to another RustDot, or to a friend. */
export function Profile() {
  const prefs = usePrefs()
  const file = useRef<HTMLInputElement>(null)
  const { error, run } = useAction()
  const save = () => {
    const a = document.createElement('a')
    // the picture stays on this server
    a.href = URL.createObjectURL(new Blob([JSON.stringify({ rustdot: 1, ...prefs, wallpaper: '' }, null, 2)], { type: 'application/json' }))
    a.download = 'rustdot-profilo.json'
    a.click()
    setTimeout(() => URL.revokeObjectURL(a.href), 10_000)
  }
  return (
    <Panel title="Profilo">
      <p className="text-muted">Aspetto, disposizione e assistente in un file, da riusare su un altro RustDot o da condividere. Contiene anche le istruzioni e le scorciatoie, ma non account e password.</p>
      <input ref={file} type="file" accept="application/json,.json" hidden onChange={(e) => {
        const chosen = e.target.files?.[0]
        e.target.value = ''
        if (chosen) void run(async () => {
          const data = JSON.parse(await chosen.text().catch(() => '')) as { rustdot?: number; css?: string; instructions?: string }
          if (!data?.rustdot) throw new Error()
          const extra = [data.instructions && 'istruzioni per l’assistente', data.css && 'regole CSS'].filter(Boolean).join(' e ')
          if (confirm(`Sostituire aspetto, disposizione e assistente con quelli del file?${extra ? ` Il file contiene ${extra}: usalo solo se ti fidi di chi te l’ha dato.` : ''}`)) setPrefs(clean(data))
        })
      }} />
      <div className="flex flex-wrap gap-2">
        <Button onClick={save}>Esporta il profilo</Button>
        <Button onClick={() => file.current?.click()}>Importa un profilo</Button>
      </div>
      <Problem>{error && 'Questo file non è un profilo di RustDot.'}</Problem>
      <Saved />
    </Panel>
  )
}
