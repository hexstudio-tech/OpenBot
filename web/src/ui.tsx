import { ChevronDown, ChevronLeft, LoaderCircle } from 'lucide-react'
import { type ComponentProps, type ReactNode, useId, useState } from 'react'
import Markdown from 'react-markdown'
import remarkGfm from 'remark-gfm'

const looks = {
  primary: 'bg-carbon text-on-carbon hover:opacity-90',
  plain: 'border border-line bg-paper text-ink hover:border-muted',
  quiet: 'text-carbon hover:bg-ink/6',
  danger: 'text-danger hover:bg-ink/6',
}

export const Spinner = () => <LoaderCircle className="size-4 shrink-0 motion-safe:animate-spin" aria-hidden />

export function Button({ look = 'plain', busy, className = '', children, ...props }: ComponentProps<'button'> & { look?: keyof typeof looks; busy?: boolean }) {
  return (
    <button
      type="button"
      disabled={busy}
      className={`inline-flex min-h-11 items-center justify-center gap-2 rounded-md px-4 font-semibold transition-colors disabled:opacity-55 ${looks[look]} ${className}`}
      {...props}
    >
      {busy && <Spinner />}
      {children}
    </button>
  )
}

/** A link that looks like a button. */
export const buttonLink = (look: keyof typeof looks = 'plain') => `inline-flex min-h-11 items-center justify-center gap-2 rounded-md px-4 text-center font-semibold transition-colors ${looks[look]}`

export const out = (href: string, text: ReactNode) => <a href={href} target="_blank" rel="noreferrer" className={link}>{text}</a>

export const link = 'text-carbon underline underline-offset-2'

export const input = 'w-full min-h-11 rounded-md border border-muted/70 bg-paper px-3 py-2 text-base text-ink placeholder:text-muted'

export function Field({ label, hint, children }: { label: string; hint?: ReactNode; children: (props: { id: string; 'aria-describedby'?: string }) => ReactNode }) {
  const id = useId()
  return (
    <div>
      <label htmlFor={id} className="mb-1 block font-semibold">
        {label}
      </label>
      {children({ id, 'aria-describedby': hint ? `${id}-hint` : undefined })}
      {hint && (
        <p id={`${id}-hint`} className="mt-1 text-sm text-muted">
          {hint}
        </p>
      )}
    </div>
  )
}

export function Problem({ children }: { children?: ReactNode }) {
  return (
    <p role="alert" className={children ? 'text-danger wrap-anywhere' : 'sr-only'}>
      {children}
    </p>
  )
}

export function Page({ title, intro, back, children }: { title: string; intro?: ReactNode; back?: { href: string; name: string }; children: ReactNode }) {
  return (
    <div className="mx-auto w-full max-w-2xl px-4 pt-6 pb-10 md:pt-10">
      {back && (
        <a href={back.href} className="-mt-3 -ml-2 flex min-h-11 w-fit items-center gap-1 pr-3 text-carbon">
          <ChevronLeft className="size-5" aria-hidden />
          {back.name}
        </a>
      )}
      <h1 className="text-2xl font-bold">{title}</h1>
      {intro && <p className="mt-2 max-w-prose text-muted">{intro}</p>}
      <div className="mt-6 flex flex-col gap-8">{children}</div>
    </div>
  )
}

/** Rarely needed content, out of the way until asked for. */
export function More({ title, note, open, children }: { title: string; note?: string; open?: boolean; children: ReactNode }) {
  return (
    <details open={open} className="group border-t border-line">
      <summary className="flex min-h-12 list-none items-center gap-3 pt-1 font-semibold [&::-webkit-details-marker]:hidden">
        <span className="min-w-0 grow">{title}</span>
        {note && <span className="shrink-0 text-sm font-normal text-muted">{note}</span>}
        <ChevronDown className="size-5 shrink-0 text-muted group-open:rotate-180" aria-hidden />
      </summary>
      <div className="pt-2 pb-1">{children}</div>
    </details>
  )
}

export function Panel({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h2 className="mb-3 text-lg font-bold">{title}</h2>
      <div className="flex flex-col items-stretch gap-4 rounded-lg border border-line bg-paper p-4">{children}</div>
    </section>
  )
}

export function Prose({ children }: { children: string }) {
  return (
    <div className="prose">
      <Markdown
        remarkPlugins={[remarkGfm]}
        components={{
          a: ({ href, children }) => (
            <a href={href} target="_blank" rel="noreferrer">
              {children}
            </a>
          ),
          img: ({ alt }) => <span>[Immagine: {alt}]</span>, // external images could carry data out
        }}
      >
        {children}
      </Markdown>
    </div>
  )
}

export function Copy({ text }: { text: string }) {
  const [copied, setCopied] = useState(false)
  return <Button onClick={() => void navigator.clipboard.writeText(text).then(() => setCopied(true))}>{copied ? 'Copiato' : 'Copia'}</Button>
}

/** One choice among a few, all visible. */
export function Choice<T extends string>({ label, hint, value, options, onChange }: {
  label: string
  hint?: string
  value: T
  options: readonly (readonly [T, string])[]
  onChange: (value: T) => void
}) {
  const id = useId()
  return (
    <fieldset aria-describedby={hint ? `${id}-hint` : undefined}>
      <legend className="mb-1 font-semibold">{label}</legend>
      <div className="flex flex-wrap gap-2">
        {options.map(([option, name]) => (
          <label key={option} className="flex min-h-11 grow cursor-pointer items-center justify-center rounded-md border border-muted/70 px-3 text-center has-checked:border-carbon has-checked:bg-carbon has-checked:text-on-carbon has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-carbon sm:grow-0">
            <input type="radio" name={id} className="sr-only" checked={option === value} onChange={() => onChange(option)} />
            {name}
          </label>
        ))}
      </div>
      {hint && <p id={`${id}-hint`} className="mt-1 text-sm text-muted">{hint}</p>}
    </fieldset>
  )
}

/** A choice that needs a few words: the whole card is the control. */
export function Tile({ name, checked, disabled, onChange, title, note, badge, children }: {
  name: string
  checked: boolean
  disabled?: boolean
  onChange: () => void
  title: ReactNode
  note?: ReactNode
  badge?: ReactNode
  children?: ReactNode
}) {
  return (
    <label className="tile relative flex min-h-13 cursor-pointer gap-3 rounded-md border border-line p-3 has-checked:border-carbon has-checked:ring-1 has-checked:ring-carbon has-disabled:cursor-default has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-carbon">
      <input type="radio" name={name} className="mt-0.5 size-5 shrink-0 accent-carbon outline-none" checked={checked} disabled={disabled} onChange={onChange} />
      <span className="min-w-0 grow">
        <span className="flex flex-wrap items-baseline justify-between gap-x-3">
          <span className="font-semibold wrap-anywhere">{title}</span>
          {badge && <span className="text-sm text-muted">{badge}</span>}
        </span>
        {note && <span className="mt-0.5 block text-sm text-muted">{note}</span>}
        {children}
      </span>
    </label>
  )
}

export function Toggle({ label, hint, checked, disabled, onChange }: { label: string; hint?: string; checked: boolean; disabled?: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="flex min-h-11 items-center justify-between gap-4">
      <span className="min-w-0">
        <span className="block font-semibold">{label}</span>
        {hint && <span className="block text-sm text-muted">{hint}</span>}
      </span>
      <input type="checkbox" role="switch" className="size-6 shrink-0 accent-carbon" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
    </label>
  )
}

export function Slider({ label, value, shown, ...range }: { label: string; value: number; shown: string; min: number; max: number; step: number; onChange: (value: number) => void }) {
  const { onChange, ...limits } = range
  const id = useId()
  return (
    <div>
      <label htmlFor={id} className="flex justify-between gap-3 font-semibold">
        {label} <output className="font-normal text-muted tabular-nums">{shown}</output>
      </label>
      <input id={id} type="range" className="h-11 w-full accent-carbon" aria-valuetext={shown} {...limits} value={value} onChange={(e) => onChange(Number(e.target.value))} />
    </div>
  )
}
