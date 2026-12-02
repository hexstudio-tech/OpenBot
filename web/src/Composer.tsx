import { ImagePlus, Send, X } from 'lucide-react'
import { useRef, useState } from 'react'
import { api, useAction } from './lib'
import { Spinner } from './ui'

/** Every photo becomes a JPEG: Instagram accepts nothing else, and the conversion drops the GPS position. */
async function upload(file: File) {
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

export function Composer({ label, placeholder, action, compact, text, setText, onSend }: {
  label: string
  placeholder: string
  action: string
  /** One row, for the bottom of a conversation. */
  compact?: boolean
  text: string
  setText: (text: string) => void
  onSend: (text: string, attachments: string[]) => Promise<unknown>
}) {
  const [photos, setPhotos] = useState<string[]>([])
  const { busy, error, run } = useAction()
  const file = useRef<HTMLInputElement>(null)
  const area = useRef<HTMLTextAreaElement>(null)

  const submit = async () => {
    if (busy) return
    if (!text.trim()) return area.current?.focus()
    if (await run(() => onSend(text.trim(), photos))) {
      setText('')
      setPhotos([])
    }
  }
  const add = (files: File[]) => run(async () => {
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
              <img src={`/media/${photo}`} alt={`Foto allegata ${i + 1}`} width={80} height={80} className="size-20 rounded-md object-cover" />
              <button
                type="button"
                aria-label={`Togli la foto ${i + 1}`}
                onClick={() => setPhotos(photos.filter((p) => p !== photo))}
                className="absolute -top-2 -right-2 grid size-7 place-items-center rounded-full bg-ink text-paper before:absolute before:-inset-2"
              >
                <X className="size-4" aria-hidden />
              </button>
            </li>
          ))}
        </ul>
      )}
      {error && <p role="alert" className="px-4 pt-3 text-danger wrap-anywhere">{error}</p>}
      <div className="grid grid-cols-[auto_1fr_auto] items-end p-1.5">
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
            // on phones Enter starts a new line
            if (e.ctrlKey || e.metaKey || (!e.shiftKey && matchMedia('(pointer: fine)').matches)) {
              e.preventDefault()
              void submit()
            }
          }}
          className={`block field-sizing-content max-h-[40dvh] w-full resize-none bg-transparent px-2 text-base outline-none placeholder:text-muted ${compact ? 'order-2 min-h-11 py-2.5' : 'col-span-3 min-h-24 px-3 pt-2.5'}`}
        />
        <input ref={file} type="file" accept="image/*" multiple hidden onChange={(e) => {
          void add([...(e.target.files ?? [])])
          e.target.value = ''
        }} />
        <button type="button" aria-label="Allega una foto" title="Allega una foto" disabled={busy} onClick={() => file.current?.click()} className="order-1 grid size-11 place-items-center rounded-lg text-muted transition-colors hover:bg-ink/6 hover:text-ink">
          <ImagePlus className="size-5" aria-hidden />
        </button>
        <button type="submit" disabled={busy} className="order-3 col-start-3 inline-flex min-h-11 min-w-11 items-center justify-center gap-2 rounded-lg bg-carbon px-3 font-semibold text-on-carbon transition-opacity hover:opacity-90 disabled:opacity-55">
          {busy ? <Spinner /> : <Send className="size-4" aria-hidden />}
          <span className={compact ? 'sr-only sm:not-sr-only' : ''}>{action}</span>
        </button>
      </div>
    </form>
  )
}
