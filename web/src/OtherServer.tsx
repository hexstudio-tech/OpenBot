import { useState } from 'react'
import { api, useAction } from './lib'
import { blank, type Pick, type Server } from './Model'
import { Button, Field, input, Problem, Tile, Toggle } from './ui'

/** A server at an address of the owner's, maybe on a computer that sleeps. */
export function OtherServer({ choice, pick }: Pick) {
  const [server, setServer] = useState<Server>()
  const [url, setUrl] = useState(choice && !choice.service && !choice.engine ? choice.url : '')
  const [key, setKey] = useState('')
  const { busy, error, run } = useAction()
  const mine = choice && !choice.service && !choice.engine ? choice : null
  const home = server?.home && server.url === mine?.url ? server : undefined
  const wake = (mac: string) => pick({ ...mine!, mac }, { name: mine!.model, context: mine!.context })
  return (
    <>
      <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); void run(async () => setServer((await api<Server[]>('POST', '/api/models', { url, api_key: key }))[0])) }}>
        <Field label="Indirizzo" hint="Qualunque server compatibile con l’API di OpenAI, anche su un altro computer di casa.">
          {(p) => <input {...p} type="url" required placeholder="http://192.168.1.20:8000" className={input} value={url} onChange={(e) => setUrl(e.target.value)} />}
        </Field>
        <Field label="Chiave API (se richiesta)">
          {(p) => <input {...p} type="password" autoComplete="off" className={input} value={key} onChange={(e) => setKey(e.target.value)} />}
        </Field>
        <Button type="submit" busy={busy}>Cerca i modelli</Button>
      </form>
      {server && (
        <fieldset className="border-t border-line pt-3">
          <legend className="float-left mb-2 w-full font-semibold">{server.name} <span className="font-normal text-muted">{server.url}</span></legend>
          {server.models.length === 0 && <p className="clear-both text-muted">Nessun modello scaricato.</p>}
          <div className="clear-both grid gap-2">
            {server.models.map((m) => (
              <Tile
                key={m.name} name="server-model" title={<span translate="no">{m.name}</span>} checked={mine?.url === server.url && mine.model === m.name}
                onChange={() => pick({ ...blank, api_key: key, kind: server.kind, url: server.url, model: m.name, context: m.context, mac: server.mac && mine?.url === server.url ? mine.mac : '' }, { ...m, size: undefined })}
                note={m.tools ? undefined : <span className="text-danger">Non sa usare gli strumenti</span>}
              />
            ))}
          </div>
        </fieldset>
      )}
      {mine && (home || mine.mac) && (
        <div className="space-y-3 border-t border-line pt-3">
          <Toggle
            label="Sveglialo quando serve"
            hint="Se quel computer dorme, RustDot gli manda il segnale di risveglio e aspetta che il modello risponda. Nel BIOS deve essere attivo Wake-on-LAN, e serve il cavo di rete."
            checked={!!mine.mac}
            onChange={(on) => wake(on ? home?.mac || '00:00:00:00:00:00' : '')}
          />
          {mine.mac && (
            <Field label="Indirizzo della sua scheda di rete" hint="L’ho letto dalla rete di casa, se quel computer era acceso.">
              {(p) => <input {...p} required spellCheck={false} className={`${input} font-mono`} value={mine.mac} onChange={(e) => wake(e.target.value)} />}
            </Field>
          )}
        </div>
      )}
      <Problem>{error}</Problem>
    </>
  )
}
