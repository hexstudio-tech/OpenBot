import { type ReactNode, useState } from 'react'
import { api, useAction } from './lib'
import { Button, Copy, Field, input, link, More, Panel, Problem } from './ui'

export type Service = { id: 'gokapi' | 'figma'; label: string | null; plugin_link?: string }

const out = (href: string, text: string) => <a href={href} target="_blank" rel="noreferrer" className={link}>{text}</a>

const about: Record<Service['id'], { name: string; covers: string; token: string; steps: ReactNode[]; url?: string }> = {
  gokapi: {
    name: 'Gokapi',
    covers: 'Per condividere file con un link: li carica sul tuo server Gokapi, con scadenza e password.',
    token: 'Chiave API',
    url: 'https://file.esempio.it',
    steps: [
      <>Se non hai ancora Gokapi, {out('https://gokapi.readthedocs.io/en/latest/setup.html', 'installalo')} su questo computer o su un server.</>,
      <>Nel suo pannello apri «API» e crea una chiave con i permessi per vedere, caricare ed eliminare file.</>,
    ],
  },
  figma: {
    name: 'Figma',
    covers: 'Per leggere progetti, rispondere ai commenti, esportare immagini e creare nuove schermate.',
    token: 'Token personale',
    steps: [
      <>In Figma apri Impostazioni, Sicurezza e crea un {out('https://developers.figma.com/docs/rest-api/personal-access-tokens/', 'token di accesso personale')}.</>,
      <>Scegli i permessi per leggere il tuo profilo, leggere il contenuto dei file, leggere e scrivere i commenti.</>,
    ],
  },
}

export function ServicePanel({ service, reload }: { service: Service; reload: () => void }) {
  const info = about[service.id]
  const [url, setUrl] = useState('')
  const [token, setToken] = useState('')
  const { busy, error, run } = useAction()
  return (
    <Panel title={info.name}>
      <p className="text-muted">{info.covers}</p>
      {service.label && (
        <div className="flex items-center justify-between gap-3 border-t border-line pt-3">
          <div className="min-w-0">
            <p className="truncate font-semibold" translate="no">{service.label}</p>
            <p className="text-done">Collegato</p>
          </div>
          <Button look="danger" disabled={busy} onClick={() => {
            if (confirm(`Scollegare ${info.name}? OpenBot non potrà più usarlo.`)) void run(async () => { await api('DELETE', `/api/services/${service.id}`); reload() })
          }}>Scollega</Button>
        </div>
      )}
      {service.plugin_link && (
        <More title="Porta i disegni dentro Figma" note="Una volta sola">
          <ol className="list-decimal space-y-2 pl-5">
            <li>Scarica in una stessa cartella <a className={link} href="/figma/manifest.json" download>manifest.json</a> e <a className={link} href="/figma/code.js" download>code.js</a>.</li>
            <li>Nell’app Figma per computer apri un file, poi Plugin, Sviluppo, «Importa plugin da manifest» e scegli manifest.json.</li>
            <li>Avvia il plugin OpenBot e incolla questo collegamento. Trovi lì ogni schermata che chiedi di disegnare.</li>
          </ol>
          <Field label="Collegamento del plugin" hint="Chi lo conosce può leggere i tuoi disegni: non condividerlo.">
            {(p) => (
              <div className="flex gap-2">
                <input {...p} readOnly value={service.plugin_link} className={`${input} font-mono`} onFocus={(e) => e.target.select()} />
                <Copy text={service.plugin_link!} />
              </div>
            )}
          </Field>
        </More>
      )}
      <More title={service.label ? 'Cambia la chiave' : `Collega ${info.name}`}>
        <ol className="list-decimal space-y-2 pl-5">{info.steps.map((step, i) => <li key={i}>{step}</li>)}</ol>
        <form className="mt-4 space-y-4" onSubmit={(e) => {
          e.preventDefault()
          void run(async () => { await api('PUT', `/api/services/${service.id}`, { url, token }); setToken(''); reload() })
        }}>
          {info.url && <Field label="Indirizzo">{(p) => <input {...p} required type="url" placeholder={info.url} className={input} value={url} onChange={(e) => setUrl(e.target.value)} />}</Field>}
          <Field label={info.token}>{(p) => <input {...p} required type="password" autoComplete="off" className={input} value={token} onChange={(e) => setToken(e.target.value)} />}</Field>
          <Button type="submit" busy={busy}>{service.label ? 'Salva la chiave' : `Collega ${info.name}`}</Button>
        </form>
      </More>
      <Problem>{error}</Problem>
    </Panel>
  )
}
