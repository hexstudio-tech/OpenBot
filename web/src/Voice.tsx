import { Mic, Square, Volume2 } from 'lucide-react'
import { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { DownloadCard } from './Download'
import { api, useAction, useData } from './lib'
import { languages, type Prefs, setPrefs, usePrefs } from './prefs'
import { pieces, wav } from './speech'
import { Button, Choice, Field, input, link, out, Panel, Problem, Slider, Spinner } from './ui'

type Installed = { possible: boolean; listen: boolean; speak: boolean }
export const useVoice = () => useData<Installed>('/api/voice', (e) => e.type === 'download' || e.type === 'reload')

// ---- reading aloud: one voice for the whole page

const player = new Audio()
let now: { id: string; stop: () => void } | undefined
let problem = ''
const watchers = new Set<() => void>()
const changed = () => watchers.forEach((w) => w())
const watch = (w: () => void) => (watchers.add(w), () => void watchers.delete(w))

/** Phones let a page talk only if it was touched: an empty sound during the touch is enough. */
export function unlock() {
  if (now) return
  player.src = URL.createObjectURL(new Blob([wav(new Float32Array(160), 16000)], { type: 'audio/wav' }))
  player.play().catch(() => {}) // the next touch will do
}

export const hush = () => now?.stop()

export async function read(id: string, text: string, prefs: Pick<Prefs, 'voice' | 'voiceSpeed' | 'voiceLang'>) {
  hush()
  const cancel = new AbortController()
  const mine = { id, stop: () => { cancel.abort(); player.pause(); if (now === mine) now = undefined; changed() } }
  now = mine
  problem = ''
  changed()
  const load = async (text: string) => {
    const response = await fetch('/api/voice/speak', {
      method: 'POST', signal: cancel.signal, headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ text, voice: prefs.voice, speed: prefs.voiceSpeed, lang: prefs.voiceLang }),
    })
    if (!response.ok) throw new Error((await response.json().catch(() => null))?.error ?? 'La voce non risponde')
    return URL.createObjectURL(await response.blob())
  }
  try {
    const all = pieces(text)
    let next = all.length ? load(all[0]) : undefined
    for (let i = 0; next && now === mine; i++) {
      const url = await next
      // prepared while this one is heard
      next = i + 1 < all.length ? load(all[i + 1]) : undefined
      next?.catch(() => {}) // told when its turn comes
      player.src = url
      const ended = new Promise((done) => {
        player.onended = player.onerror = done
        cancel.signal.addEventListener('abort', done)
      })
      await player.play()
      await ended
      URL.revokeObjectURL(url)
    }
  } catch (e) {
    if (!cancel.signal.aborted) problem = (e as Error).name === 'NotAllowedError' ? 'Il browser non lascia partire la voce da sola: premi Ascolta.' : (e as Error).message
  }
  if (now === mine) now = undefined
  changed()
}

export function Listen({ id, text }: { id: string; text: string }) {
  const prefs = usePrefs()
  const on = useSyncExternalStore(watch, () => now?.id === id)
  const error = useSyncExternalStore(watch, () => problem)
  const [mine, setMine] = useState(false)
  return (
    <>
      <button type="button" onClick={() => { setMine(true); on ? hush() : void read(id, text, prefs) }} className="-ml-2 inline-flex min-h-11 items-center gap-1.5 rounded-md px-2 text-sm text-muted hover:bg-ink/6 hover:text-ink">
        {on ? <Square className="size-4 fill-current" aria-hidden /> : <Volume2 className="size-4" aria-hidden />}
        {on ? 'Ferma la voce' : 'Ascolta'}
      </button>
      {mine && <Problem>{error}</Problem>}
    </>
  )
}

/** Reads the answer that has just arrived, when the owner wants it. */
export function useReadAloud(running: boolean, last: { id: number; role: string; content: string } | undefined) {
  const prefs = usePrefs()
  const { data } = useVoice()
  const was = useRef(running)
  useEffect(() => {
    const finished = was.current && !running
    was.current = running
    if (!finished || !data?.speak || last?.role !== 'assistant' || !last.content) return
    if (prefs.readAloud === 'always' || (prefs.readAloud === 'dictated' && sessionStorage.getItem('dettato'))) void read(String(last.id), last.content, prefs)
  }, [running, last?.id])
  useEffect(() => hush, [])
}

// ---- dictation

const LONGEST = 4 * 60

/** From what the browser records, in any format, to what the transcription reads. */
async function transcribe(recording: Blob) {
  const context = new OfflineAudioContext(1, 1, 16000)
  const sound = await context.decodeAudioData(await recording.arrayBuffer()) // already at 16 kHz
  const mono = new Float32Array(sound.length)
  for (let c = 0; c < sound.numberOfChannels; c++) sound.getChannelData(c).forEach((s, i) => { mono[i] += s / sound.numberOfChannels })
  return (await api<{ text: string }>('POST', '/api/voice/listen', new Blob([wav(mono, 16000)], { type: 'audio/wav' }))).text
}

/** The microphone button. What it hears goes to the text, where it can be corrected before sending. */
export function Dictate({ onText, onProblem }: { onText: (text: string) => void; onProblem: (text: string) => void }) {
  const { data } = useVoice()
  const [state, setState] = useState<'idle' | 'recording' | 'writing'>('idle')
  const [seconds, setSeconds] = useState(0)
  const recorder = useRef<MediaRecorder>(undefined)
  const bars = useRef<HTMLSpanElement>(null)
  const discard = useRef(false)
  useEffect(() => () => { discard.current = true; if (recorder.current?.state === 'recording') recorder.current.stop() }, [])

  const start = async () => {
    onProblem('')
    if (!data?.possible) return onProblem('La voce non è disponibile per questo tipo di computer.')
    if (!data.listen) return onProblem('Per dettare installa prima la dettatura: Impostazioni, Voce.')
    if (!navigator.mediaDevices) return onProblem('Il browser dà il microfono solo a un indirizzo https oppure al computer di RustDot. Attiva l’accesso da fuori nelle Impostazioni.')
    let stream: MediaStream
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true } })
    } catch (e) {
      return onProblem((e as Error).name === 'NotFoundError' ? 'Questo dispositivo non ha un microfono.' : 'Il browser non può usare il microfono: permettilo dalle impostazioni di questo sito.')
    }
    hush()
    const chunks: Blob[] = []
    const r = new MediaRecorder(stream)
    recorder.current = r
    discard.current = false
    const context = new AudioContext()
    const meter = context.createAnalyser()
    meter.fftSize = 64
    context.createMediaStreamSource(stream).connect(meter)
    const levels = new Uint8Array(meter.frequencyBinCount)
    const begin = Date.now()
    const timer = setInterval(() => {
      const passed = (Date.now() - begin) / 1000
      setSeconds(Math.floor(passed))
      meter.getByteFrequencyData(levels)
      ;[...(bars.current?.children ?? [])].forEach((bar, i) => { (bar as HTMLElement).style.transform = `scaleY(${0.15 + (levels[i * 3 + 1] / 255) * 0.85})` })
      if (passed > LONGEST && r.state === 'recording') r.stop()
    }, 80)
    r.ondataavailable = (e) => chunks.push(e.data)
    r.onstop = async () => {
      clearInterval(timer)
      stream.getTracks().forEach((t) => t.stop())
      void context.close()
      if (discard.current) return setState('idle')
      setState('writing')
      try {
        const text = await transcribe(new Blob(chunks, { type: r.mimeType }))
        if (text) onText(text)
        else onProblem('Non ho sentito parole. Riprova più vicino al microfono.')
      } catch (e) {
        onProblem((e as Error).message)
      }
      setState('idle')
    }
    r.start()
    setSeconds(0)
    setState('recording')
  }

  if (state === 'writing') return <span role="status" className="absolute inset-x-1.5 bottom-1.5 z-1 flex min-h-11 items-center gap-2 bg-paper px-3 text-muted"><Spinner /> Trascrivo…</span>
  if (state === 'recording') {
    return (
      // over the other buttons: on a phone there is no room beside them
      <span className="absolute inset-x-1.5 bottom-1.5 z-1 flex items-center justify-end gap-2 bg-paper pl-2">
        <span ref={bars} aria-hidden className="flex h-6 items-center gap-0.5">{Array.from({ length: 7 }, (_, i) => <span key={i} className="h-full w-1 scale-y-15 rounded-full bg-danger" />)}</span>
        <span role="timer" className="mr-auto text-sm tabular-nums">{Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, '0')}</span>
        <Button look="primary" onClick={() => recorder.current?.stop()}>Trascrivi</Button>
        <Button look="quiet" className="px-2" onClick={() => { discard.current = true; recorder.current?.stop() }}>Annulla</Button>
      </span>
    )
  }
  return (
    <button type="button" aria-label="Detta" title="Detta" onClick={() => void start()} className="grid size-11 place-items-center rounded-lg text-muted transition-colors hover:bg-ink/6 hover:text-ink">
      <Mic className="size-5" aria-hidden />
    </button>
  )
}

// ---- settings

const names = new Intl.DisplayNames('it', { type: 'language' })
const SAMPLE = 'Ciao, sono la voce che leggerà le risposte. Domani hai due impegni: alle nove il dentista e alle quindici la riunione con Marta.'

export function VoicePanel() {
  const { data, error, reload } = useVoice()
  const prefs = usePrefs()
  const { busy, error: failed, run } = useAction()
  const install = (part: string) => run(() => api('PUT', `/api/voice/${part}`))
  const speaking = useSyncExternalStore(watch, () => now?.id === 'prova')
  const trouble = useSyncExternalStore(watch, () => problem)
  const [heard, setHeard] = useState('')
  const [unheard, setUnheard] = useState('')
  if (!data) return <Problem>{error}</Problem>
  if (!data.possible) return <p>La voce non è ancora disponibile per questo tipo di computer.</p>
  const parts = [
    ['listen', 'Dettatura', 'Parli, RustDot scrive, tu correggi e invii. Riconosce da solo 25 lingue europee, italiano compreso.', 'Parakeet v3 di NVIDIA, circa 460 MB', 'https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3'],
    ['speak', 'Lettura ad alta voce', 'Dieci voci che leggono le risposte in 31 lingue.', 'Supertonic 3, circa 120 MB', 'https://huggingface.co/Supertone/supertonic-3'],
  ] as const
  return (
    <>
      <Panel title="Che cosa installare">
        <p className="text-muted">Tutto lavora sul computer di RustDot: la tua voce non va a nessun servizio esterno e le registrazioni vengono cancellate subito.</p>
        <DownloadCard kinds={['voice']} onDone={() => void reload()} />
        {parts.map(([id, name, what, model, page]) => (
          <div key={id} className="flex flex-wrap items-center gap-x-4 gap-y-2 border-t border-line pt-3">
            <div className="min-w-0 grow basis-64">
              <p className="font-semibold">{name}</p>
              <p>{what}</p>
              <p className="text-sm text-muted">{out(page, model)}</p>
            </div>
            {data[id] ? <span className="text-done">Installata</span> : <Button look="primary" busy={busy} onClick={() => install(id)}>Installa</Button>}
          </div>
        ))}
        {(data.listen || data.speak) && <Button look="danger" className="-ml-4 self-start" disabled={busy} onClick={() => {
          if (confirm('Togliere la voce da questo computer? Puoi reinstallarla quando vuoi.')) void run(async () => { hush(); await api('DELETE', '/api/voice'); await reload() })
        }}>Disinstalla la voce</Button>}
        <Problem>{failed}</Problem>
      </Panel>
      {data.listen && (
        <Panel title="Prova la dettatura">
          <p>Premi il microfono, di’ una frase e poi «Trascrivi».</p>
          <div className="relative min-h-14 p-1.5"><Dictate onText={setHeard} onProblem={setUnheard} /></div>
          {heard && <p role="status" className="border-l-2 border-line pl-3">{heard}</p>}
          <Problem>{unheard}</Problem>
        </Panel>
      )}
      {data.speak && (
        <Panel title="Voce delle risposte">
          <Choice label="Voce" value={String(prefs.voice)} options={Array.from({ length: 10 }, (_, i) => [String(i), String(i + 1)] as const)} onChange={(v) => setPrefs({ voice: Number(v) })} />
          <Slider label="Velocità" value={prefs.voiceSpeed} shown={`${prefs.voiceSpeed.toLocaleString('it-IT')}×`} min={0.7} max={1.6} step={0.05} onChange={(voiceSpeed) => setPrefs({ voiceSpeed })} />
          <Field label="Lingua delle risposte" hint="La voce pronuncia tutto con questa lingua.">
            {(p) => <select {...p} className={input} value={prefs.voiceLang} onChange={(e) => setPrefs({ voiceLang: e.target.value })}>{languages.map((l) => [l, names.of(l) ?? l]).sort((a, b) => a[1].localeCompare(b[1])).map(([l, name]) => <option key={l} value={l}>{name}</option>)}</select>}
          </Field>
          <Button className="self-start" onClick={() => (speaking ? hush() : void read('prova', SAMPLE, prefs))}>{speaking ? <Square className="size-4 fill-current" aria-hidden /> : <Volume2 className="size-4" aria-hidden />}{speaking ? 'Ferma' : 'Ascolta questa voce'}</Button>
          <Choice label="Leggere da solo le risposte" hint="Sotto ogni risposta c’è comunque il pulsante Ascolta." value={prefs.readAloud} options={[['never', 'Mai'], ['dictated', 'Quando ho dettato'], ['always', 'Sempre']]} onChange={(readAloud) => setPrefs({ readAloud })} />
          <Problem>{trouble}</Problem>
        </Panel>
      )}
      <p className="text-sm text-muted">Il programma che le fa funzionare è {out('https://github.com/k2-fsa/sherpa-onnx', 'sherpa-onnx')}. Dal telefono il microfono richiede l’indirizzo https: si attiva in <a href="#/impostazioni/accesso" className={link}>Accesso</a>.</p>
    </>
  )
}
