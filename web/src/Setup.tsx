import { useEffect } from 'react'
import { type Data as Accounts, ProviderPanel } from './Accounts'
import { useData } from './lib'
import { usePrefs } from './prefs'
import { NotificationsPanel } from './Notifications'
import { ServicePanel } from './Services'
import { ModelPanel } from './Model'
import type { Data } from './Settings'
import { AwakePanel, AutostartPanel } from './System'
import { TunnelPanel } from './Tunnel'
import { buttonLink, Copy, Page, Panel, Problem } from './ui'

const steps = [
  ['Indirizzo', 'Per usare OpenBot dal telefono e da qualsiasi posto.'],
  ['Modello', 'Il programma che legge le tue richieste. Può girare su questo computer oppure usare un tuo abbonamento o una chiave API.'],
  ['Account', 'Collega solo quello che ti serve. Puoi farlo anche più avanti, dalla pagina Account.'],
  ['Dispositivi', 'Ultimo passo: entra dagli altri dispositivi.'],
] as const

/** The first configuration, one thing at a time. Every step can be skipped and done again. */
export function Setup({ step }: { step: number }) {
  const { name } = usePrefs()
  const settings = useData<Data>('/api/settings')
  const accounts = useData<Accounts>('/api/accounts')
  const last = step === steps.length
  useEffect(() => {
    // connecting an account leaves this page: the way back is kept until the end
    sessionStorage.setItem('configura', String(step))
  }, [step])
  const done = [settings.data?.public_url.startsWith('https'), settings.data?.model, accounts.data && (accounts.data.providers.some((p) => p.accounts.length) || accounts.data.services.some((s) => s.label)), true][step - 1]
  const url = settings.data?.public_url ?? ''
  const leave = () => sessionStorage.removeItem('configura')

  return (
    <Page title={steps[step - 1][0]} intro={steps[step - 1][1]}>
      <ol className="-mt-2 flex gap-2" aria-label="Passaggi">
        {steps.map(([title], i) => (
          <li key={title} className="min-w-0 grow basis-0">
            <a href={`#/configura?passo=${i + 1}`} aria-current={i + 1 === step ? 'step' : undefined} className={`block min-h-11 truncate border-t-4 pt-1.5 text-sm ${i < step ? 'border-carbon text-ink' : 'border-line text-muted'} ${i + 1 === step ? 'font-semibold' : ''}`}>
              <span className="sr-only">Passo {i + 1}: </span>{title}
            </a>
          </li>
        ))}
      </ol>
      <Problem>{settings.error || accounts.error}</Problem>
      {step === 1 && <TunnelPanel next="/configura?passo=2" />}
      {step === 2 && settings.data && <ModelPanel current={settings.data.model} reload={settings.reload} />}
      {step === 3 && accounts.data?.providers.map((p) => <ProviderPanel key={p.id} provider={p} reload={accounts.reload} />)}
      {step === 3 && accounts.data?.services.map((s) => <ServicePanel key={s.id} service={s} reload={accounts.reload} />)}
      {last && (
        <>
          <Panel title="Telefono e altri computer">
            {url.startsWith('https') ? (
              <>
                <p>Apri questo indirizzo ed entra con la tua password:</p>
                <div className="flex items-center gap-2">
                  <strong className="min-w-0 grow text-lg wrap-anywhere" translate="no">{url.replace('https://', '')}</strong>
                  <Copy text={url} />
                </div>
                <p className="text-muted">Sul telefono, dal menu del browser, scegli «Aggiungi a schermata Home»: {name} si aprirà come un’app.</p>
              </>
            ) : (
              <p>Manca l’indirizzo: senza, {name} si apre solo da questo computer. <a href="#/configura?passo=1" className="text-carbon underline underline-offset-2">Torna al primo passo</a>.</p>
            )}
          </Panel>
          <NotificationsPanel />
          <AutostartPanel />
          <AwakePanel />
        </>
      )}
      <div className="flex flex-wrap items-center justify-between gap-3 border-t border-line pt-4">
        {step > 1 ? <a href={`#/configura?passo=${step - 1}`} className={buttonLink('quiet')}>Indietro</a> : <a href="#/" onClick={leave} className={buttonLink('quiet')}>Esci dalla configurazione</a>}
        {last ? (
          <a href="#/" onClick={leave} className={buttonLink('primary')}>Inizia a usare {name}</a>
        ) : (
          <a href={`#/configura?passo=${step + 1}`} className={buttonLink(done ? 'primary' : 'plain')}>{done ? 'Continua' : 'Salta per ora'}</a>
        )}
      </div>
    </Page>
  )
}
