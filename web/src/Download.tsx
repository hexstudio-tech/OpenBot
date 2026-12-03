import { useEffect, useRef } from 'react'
import { gigabytes } from './fit'
import { api, useAction, useData } from './lib'
import { Button, Problem, Spinner } from './ui'

type Kind = 'model' | 'program' | 'voice'
export type Job = {
  name: string
  from: string
  kind: Kind
  running: boolean
  phase: 'download' | 'check' | 'install'
  done: number
  total: number
  error?: string
  stopped?: boolean
  result?: Record<string, unknown>
} | null

export const useDownload = () => useData<Job>('/api/download', (e) => e.type === 'download' || e.type === 'reload')

const phases = { download: 'Scarico', check: 'Controllo che i file siano intatti', install: 'Installo' }

/** Seconds left, from the speed of the last moments. */
function useLeft(job: Job | undefined) {
  const samples = useRef<[number, number][]>([])
  if (!job?.running || job.phase !== 'download') {
    samples.current = []
    return 0
  }
  const now = Date.now()
  const last = samples.current.at(-1)
  if (last && job.done < last[1]) samples.current = []
  if (!last || now - last[0] > 500) samples.current = [...samples.current.filter(([at]) => now - at < 20_000), [now, job.done]]
  const [first] = samples.current
  const speed = first && now - first[0] > 3000 ? (job.done - first[1]) / ((now - first[0]) / 1000) : 0
  return speed > 0 ? (job.total - job.done) / speed : 0
}
const left = (s: number) => (s > 5400 ? `circa ${Math.round(s / 3600)} ore` : s > 90 ? `circa ${Math.round(s / 60)} minuti` : 'circa un minuto')

/** What is being downloaded now, or how the last one ended. `children` follows a success. */
export function DownloadCard({ kinds, onDone, children }: { kinds: Kind[]; onDone?: (result: Record<string, unknown>) => void; children?: (result: Record<string, unknown>) => React.ReactNode }) {
  const { data: job } = useDownload()
  const { busy, error, run } = useAction()
  const seconds = useLeft(job)
  const was = useRef(false)
  const card = useRef<HTMLDivElement>(null)
  const tell = useRef(onDone)
  tell.current = onDone
  useEffect(() => {
    if (was.current && job && !job.running && job.result) tell.current?.(job.result)
    if (job?.running && !was.current) card.current?.scrollIntoView({ block: 'center' }) // far from the button that started it
    was.current = !!job?.running
  }, [job?.running])
  if (!job) return null
  if (!kinds.includes(job.kind)) return job.running ? <p className="text-muted">Sto scaricando {job.name}: il resto può partire quando ha finito.</p> : null
  const known = job.total > 0
  const percent = known ? Math.min(100, Math.floor((job.done / job.total) * 100)) : undefined
  const close = () => run(() => api('DELETE', '/api/download'))
  return (
    <div ref={card} className="rounded-md border border-carbon p-3">
      <p className="font-semibold wrap-anywhere" translate="no">{job.name}</p>
      <p className="text-sm text-muted">Da: {job.from}</p>
      {job.running ? (
        <>
          <p role="status" className="mt-2 flex items-center gap-2"><Spinner /> {phases[job.phase]}{known ? '' : '…'}{percent !== undefined && <span className="ml-auto tabular-nums">{percent}%</span>}</p>
          <progress className="meter mt-1" max={100} value={percent} aria-label={phases[job.phase]} />
          <p className="mt-1 min-h-5 text-sm text-muted tabular-nums">
            {job.phase === 'download' && known && `${gigabytes(job.done)} di ${gigabytes(job.total)}`}
            {seconds > 0 && `, ${left(seconds)}`}
          </p>
          <div className="mt-2 flex flex-wrap items-center gap-x-3">
            <Button busy={busy} onClick={close}>Interrompi</Button>
            <span className="text-sm text-muted">Puoi chiudere la pagina: continua da solo.</span>
          </div>
        </>
      ) : (
        <>
          {job.result && <p role="status" className="mt-2 font-semibold text-done">Completato.</p>}
          {job.stopped && <p role="status" className="mt-2">Interrotto. {job.kind === 'model' && 'Se lo scarichi di nuovo riparte da dove era arrivato.'}</p>}
          {job.error && <Problem>Non riuscito: {job.error}</Problem>}
          <div className="mt-2 flex flex-wrap gap-2">
            {job.result && children?.(job.result)}
            <Button look="quiet" busy={busy} onClick={close}>Chiudi</Button>
          </div>
        </>
      )}
      <Problem>{error}</Problem>
    </div>
  )
}
