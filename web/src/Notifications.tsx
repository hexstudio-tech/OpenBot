import { useEffect, useState } from 'react'
import { api, focusMain, useAction, useData } from './lib'
import { Button, Panel, Problem } from './ui'

const supported = 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window

/** This device's subscription, if it was made for this server's key. */
async function subscription(key: string) {
  const worker = await navigator.serviceWorker.getRegistration()
  const found = await worker?.pushManager.getSubscription()
  const bytes = new Uint8Array(found?.options.applicationServerKey ?? [])
  const text = btoa(String.fromCharCode(...bytes)).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '')
  return text === key ? found : undefined
}

/** Follows the notifications' links, clears them once answered and renews the subscription. */
export function useNotifications(waiting: number | undefined) {
  useEffect(() => {
    if (!supported) return
    const follow = (event: MessageEvent) => {
      if (event.data?.open) location.hash = event.data.open
    }
    navigator.serviceWorker.addEventListener('message', follow)
    const renew = async () => {
      if (!(await navigator.serviceWorker.getRegistration())) return
      const { key } = await api<{ key: string }>('GET', '/api/push')
      const found = await subscription(key)
      // after a new login, or when the browser changed the address by itself
      if (found) await api('PUT', '/api/push', { endpoint: found.endpoint })
    }
    renew().catch(console.warn) // retried at the next opening
    return () => navigator.serviceWorker.removeEventListener('message', follow)
  }, [])
  useEffect(() => {
    if (!supported || waiting !== 0) return
    const clear = async () => {
      const worker = await navigator.serviceWorker.getRegistration()
      for (const note of (await worker?.getNotifications({ tag: 'conferma' })) ?? []) note.close()
    }
    clear().catch(console.warn)
  }, [waiting])
}

export function NotificationsPanel() {
  const { data, error } = useData<{ key: string }>('/api/push', () => false)
  const [active, setActive] = useState<boolean>()
  const [blocked, setBlocked] = useState(supported && Notification.permission === 'denied')
  const action = useAction()
  useEffect(() => {
    if (supported && data) subscription(data.key).then((found) => setActive(!!found), () => setActive(false))
  }, [data])

  const enable = (key: string) => action.run(async () => {
    // first of all, or Safari no longer links the question to the tap
    const answer = await Notification.requestPermission()
    setBlocked(answer === 'denied')
    if (answer !== 'granted') return
    await navigator.serviceWorker.register('/sw.js')
    const worker = await navigator.serviceWorker.ready
    await (await worker.pushManager.getSubscription())?.unsubscribe() // may belong to an older key
    const made = await worker.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key }).catch((e) => {
      throw new Error(`Il browser non riesce ad attivare le notifiche (${e.message})`)
    })
    worker.active?.postMessage('first')
    try {
      await api('PUT', '/api/push', { endpoint: made.endpoint, welcome: true })
    } catch (e) {
      await made.unsubscribe()
      throw e
    }
    setActive(true)
    focusMain()
  })
  const disable = (key: string) => action.run(async () => {
    const found = await subscription(key)
    if (found) {
      await api('DELETE', '/api/push', { endpoint: found.endpoint })
      await found.unsubscribe()
    }
    setActive(false)
    focusMain()
  })

  const content = () => {
    if (!isSecureContext) return <p>Per ricevere notifiche apri RustDot da un indirizzo https, come quello del tunnel Cloudflare.</p>
    if (!supported) return <p>Questo browser non riceve notifiche. Su iPhone e iPad apri RustDot in Safari, tocca Condividi e «Aggiungi alla schermata Home»: poi aprilo da lì e torna in questa pagina.</p>
    if (blocked) return <p>Le notifiche di RustDot sono bloccate su questo dispositivo. Consentile nelle impostazioni del browser o del telefono, poi ricarica la pagina.</p>
    if (!data || active === undefined) return <p className="text-muted">{error ? '' : 'Controllo questo dispositivo…'}</p>
    return (
      <>
        <p role="status">{active ? 'Questo dispositivo ti avvisa quando una richiesta aspetta la tua conferma.' : 'Ricevi un avviso su questo dispositivo quando una richiesta aspetta la tua conferma, anche a RustDot chiuso.'}</p>
        <Button className="self-start" busy={action.busy} onClick={() => (active ? disable(data.key) : enable(data.key))}>
          {active ? 'Disattiva le notifiche' : 'Attiva le notifiche'}
        </Button>
      </>
    )
  }
  return (
    <Panel title="Notifiche">
      {content()}
      <Problem>{error || action.error}</Problem>
    </Panel>
  )
}
