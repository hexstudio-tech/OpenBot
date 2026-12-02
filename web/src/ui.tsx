import { ChevronDown, LoaderCircle } from 'lucide-react'
import { type ComponentProps, type ReactNode, useId } from 'react'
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

export function Page({ title, intro, children }: { title: string; intro?: ReactNode; children: ReactNode }) {
  return (
    <div className="mx-auto w-full max-w-2xl px-4 pt-6 pb-10 md:pt-10">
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
