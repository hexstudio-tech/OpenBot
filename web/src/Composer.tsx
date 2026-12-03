import { BookOpenCheck, FileText, ImagePlus, Paperclip, Send, X } from 'lucide-react'
import { useRef, useState } from 'react'
import { api, useAction } from './lib'
import { usePrefs } from './prefs'
import { useSkills } from './Skills'
import { Spinner } from './ui'
import { Dictate, unlock } from './Voice'

/** Every photo becomes a JPEG: Instagram accepts nothing else, and the conversion drops the GPS position. */
export async function uploadPhoto(file: File) {
  const bitmap = await createImageBitmap(file).catch(() => {
    throw new Error(`Il browser non riesce ad aprire ${file.name}. Prova con una foto JPEG o PNG.`)
  })
  const scale = Math.min(1, 1440 / bitmap.width, 1800 / bitmap.height)
  const canvas = document.createElement('canvas')
  canvas.width = Math.round(bitmap.width * scale)
  canvas.height = Math.round(bitmap.height * scale)
  const context = canvas.getContext('2d')!
  context.fillStyle = '#fff' // transparent PNGs would turn black
  context.fillRect(0, 0, canvas.width, canvas.height)
  context.drawImage(bitmap, 0, 0, canvas.width, canvas.height)
  const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, 'image/jpeg', 0.9))
  if (!blob) throw new Error('Non riesco a convertire la foto.')
  return (await api<{ name: string }>('POST', '/api/photos', blob)).name
}

/** Files keep everything, photos are the ones without a dash in the name. */
const uploadFile = async (file: File) => (await api<{ name: string }>('POST', `/api/files?name=${encodeURIComponent(file.name)}`, file)).name
export const isPhoto = (name: string) => !name.includes('-')
export const fileName = (name: string) => name.slice(name.indexOf('-') + 1)

export function Composer({ label, placeholder, action, compact, skills = true, text, setText, onSend }: {
  label: string
  placeholder: string
  action: string
  /** One row, for the bottom of a conversation. */
  compact?: boolean
  /** Lets the owner choose a skill. */
  skills?: boolean
  text: string
  setText: (text: string) => void
  onSend: (text: string, attachments: string[], skill: string) => Promise<unknown>
}) {
  const [photos, setPhotos] = useState<string[]>([])
  const { busy, error, run } = useAction()
  const photo = useRef<HTMLInputElement>(null)
  const file = useRef<HTMLInputElement>(null)
  const { enter, readAloud } = usePrefs()
  const { data: known } = useSkills()
  const [skill, setSkill] = useState('')
  const [unheard, setUnheard] = useState('')
  const dictated = useRef(false)
  const area = useRef<HTMLTextAreaElement>(null)
  const latest = useRef(text) // what was written while the voice became text stays
  latest.current = text

  const submit = async () => {
    if (busy) return
    if (!text.trim()) return area.current?.focus()
    // the answer is read when the question was spoken
    if (dictated.current) sessionStorage.setItem('dettato', '1')
    else sessionStorage.removeItem('dettato')
    if (readAloud !== 'never') unlock()
    if (await run(() => onSend(text.trim(), photos, skill))) {
      dictated.current = false
      setSkill('')
      setText('')
      setPhotos([])
    }
  }
  const add = (files: File[], upload = uploadPhoto) => run(async () => {
    for (const f of files) {
      const name = await upload(f)
      setPhotos((p) => [...p, name])
    }
  })

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        void submit()
      }}
      className="rounded-xl border border-muted/70 bg-paper transition-colors focus-within:border-carbon focus-within:ring-1 focus-within:ring-carbon"
    >
      {photos.length > 0 && (
        <ul className="flex flex-wrap gap-3 px-3 pt-3">
          {photos.map((photo, i) => (
            <li key={photo} className="relative">
              {isPhoto(photo) ? (
                <img src={`/media/${photo}`} alt={`Foto allegata ${i + 1}`} width={80} height={80} className="size-20 rounded-md object-cover" />
              ) : (
                <span className="flex h-20 max-w-48 items-center gap-2 rounded-md border border-line px-3 text-sm">
                  <FileText className="size-5 shrink-0 text-muted" aria-hidden />
                  <span className="line-clamp-2 wrap-anywhere">{fileName(photo)}</span>
                </span>
              )}
              <button
                type="button"
                aria-label={isPhoto(photo) ? `Togli la foto ${i + 1}` : `Togli ${fileName(photo)}`}
                onClick={() => setPhotos(photos.filter((p) => p !== photo))}
                className="absolute -top-2 -right-2 grid size-7 place-items-center rounded-full bg-ink text-paper before:absolute before:-inset-2"
              >
                <X className="size-4" aria-hidden />
              </button>
            </li>
          ))}
        </ul>
      )}
      {skill && (
        <p className="flex items-center gap-2 px-3 pt-2 text-sm">
          <BookOpenCheck className="size-4 shrink-0 text-carbon" aria-hidden /><span className="min-w-0 truncate font-semibold">{skill}</span>
          <button type="button" aria-label={`Non usare l’abilità ${skill}`} onClick={() => setSkill('')} className="grid size-9 place-items-center rounded-md text-muted hover:bg-ink/6"><X className="size-4" aria-hidden /></button>
        </p>
      )}
      {unheard && <p role="alert" className="px-4 pt-3 text-danger">{unheard}</p>}
      {error && <p role="alert" className="px-4 pt-3 text-danger wrap-anywhere">{error}</p>}
      <div className="relative grid grid-cols-[auto_minmax(0,1fr)_auto] items-end p-1.5">
        <textarea
          ref={area}
          rows={1}
          aria-label={label}
          placeholder={placeholder}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onPaste={(e) => {
            const images = [...e.clipboardData.files].filter((f) => f.type.startsWith('image/'))
            if (images.length) void add(images)
          }}
          onKeyDown={(e) => {
            if (e.key !== 'Enter' || e.nativeEvent.isComposing) return
            const sends = enter === 'auto' ? matchMedia('(pointer: fine)').matches : enter === 'send'
            if (e.ctrlKey || e.metaKey || (!e.shiftKey && sends)) {
              e.preventDefault()
              void submit()
            }
          }}
          className={`block field-sizing-content max-h-[40dvh] w-full resize-none bg-transparent px-2 text-base outline-none placeholder:text-muted ${compact ? 'min-h-11 py-2.5 max-sm:col-span-3 sm:order-2' : 'col-span-3 min-h-24 px-3 pt-2.5'}`}
        />
        <input ref={photo} type="file" accept="image/*" multiple hidden onChange={(e) => {
          void add([...(e.target.files ?? [])])
          e.target.value = ''
        }} />
        <input ref={file} type="file" multiple hidden onChange={(e) => {
          void add([...(e.target.files ?? [])], uploadFile)
          e.target.value = ''
        }} />
        <span className="order-1 flex">
          {([['Allega una foto', ImagePlus, photo], ['Allega un file', Paperclip, file]] as const).map(([name, Icon, picker]) => (
            <button key={name} type="button" aria-label={name} title={name} disabled={busy} onClick={() => picker.current?.click()} className="grid size-11 place-items-center rounded-lg text-muted transition-colors hover:bg-ink/6 hover:text-ink">
              <Icon className="size-5" aria-hidden />
            </button>
          ))}
          {skills && !!known?.length && (
            <span className="relative grid size-11 place-items-center rounded-lg text-muted transition-colors hover:bg-ink/6 hover:text-ink has-focus-visible:outline-2 has-focus-visible:outline-carbon">
              <BookOpenCheck className="size-5" aria-hidden />
              <select aria-label="Usa un’abilità" title="Usa un’abilità" value={skill} onChange={(e) => { setSkill(e.target.value); area.current?.focus() }} className="absolute inset-0 size-full opacity-0">
                <option value="">Scelta da sola</option>
                {known.filter((s) => s.enabled).map((s) => <option key={s.name}>{s.name}</option>)}
              </select>
            </span>
          )}
          <Dictate onProblem={setUnheard} onText={(heard) => {
            dictated.current = true
            setText(latest.current.trim() ? `${latest.current.trimEnd()} ${heard}` : heard)
            area.current?.focus()
          }} />
        </span>
        <button type="submit" disabled={busy} className="order-3 col-start-3 inline-flex min-h-11 min-w-11 items-center justify-center gap-2 rounded-lg bg-carbon px-3 whitespace-nowrap font-semibold text-on-carbon transition-opacity hover:opacity-90 disabled:opacity-55">
          {busy ? <Spinner /> : <Send className="size-4" aria-hidden />}
          <span className={compact || action.length > 12 ? 'sr-only sm:not-sr-only' : ''}>{action}</span>
        </button>
      </div>
    </form>
  )
}
