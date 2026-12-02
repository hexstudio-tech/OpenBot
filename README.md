# OpenBot

Un agente IA personale che gira sul tuo computer, con i tuoi modelli. Gli affidi un incarico dal
telefono, lui lavora con i tuoi account e **ti chiede conferma prima di inviare, pubblicare o
modificare qualcosa**.

![Un'email da approvare su desktop e un post da approvare su telefono](docs/schermate.png)

Le richieste da approvare sono i moduli gialli. Mostrano esattamente cosa partirà, si possono
correggere, e aspettano anche se chiudi il browser o riavvii il server.

> **Beta.** Il ciclo completo è provato con llama.cpp e Ollama, un server MCP pubblico e un tunnel
> Cloudflare. Google e Instagram sono provati solo con servizi simulati: servono ancora prove con
> account reali. vLLM usa la stessa API di llama.cpp, ma non è stato provato.

## Cosa sa fare

| | Da solo | Dopo la tua conferma |
| --- | --- | --- |
| **Gmail** | Cerca e legge | Invia, risponde, archivia, cestina |
| **Google Calendar** | Legge gli impegni | Crea impegni e invita persone |
| **YouTube** | Statistiche, video, commenti | Risponde ai commenti, cambia titoli e descrizioni |
| **Instagram** | Profilo, post, commenti | Pubblica foto, risponde ai commenti |
| **Web** | Cerca e legge pagine | |
| **Automazioni** | Le esegue all'ora stabilita | Le crea a partire da una frase |
| **Altri servizi** | | Qualunque server MCP via HTTP |

Ogni permesso si può cambiare: chiede sempre, non chiede mai, spento.

## Installazione

Servono Linux, [Rust](https://rustup.rs), Node 22 o successivo, un compilatore C e un server di modelli acceso.

```bash
git clone https://github.com/hexstudio-tech/OpenBot.git
cd OpenBot
scripts/install.sh
```

Lo script compila e avvia OpenBot come servizio. Apri l'indirizzo che stampa, scegli la password e poi
il modello: OpenBot trova da solo Ollama (porta 11434), llama.cpp (8080) e vLLM (8000).

**Quale modello.** Deve saper usare gli strumenti («tool calling»). Con 8 GB di memoria video usa almeno
16384 token di contesto. I modelli da 3B bastano per le ricerche, ma sbagliano spesso negli incarichi
con più passaggi.

```bash
# llama.cpp: --jinja attiva gli strumenti
llama-server -m modello.gguf --jinja -c 32768 --port 8080
# vLLM: il parser dipende dal modello
vllm serve nome/modello --enable-auto-tool-choice --tool-call-parser hermes
```

## Usarlo da fuori casa

```bash
scripts/tunnel.sh                  # indirizzo temporaneo, per provare
scripts/tunnel.sh bot.esempio.it   # indirizzo fisso, su un dominio gestito da Cloudflare
```

Poi scrivi l'indirizzo in Impostazioni → Indirizzi: serve per collegare gli account e per pubblicare foto.

Sul telefono scegli «Aggiungi a schermata Home» per usarlo come un'app.

**Notifiche.** In Impostazioni → Notifiche le attivi su ogni dispositivo: arrivano quando una richiesta aspetta la
tua conferma, anche a OpenBot chiuso. Serve un indirizzo https fisso e, su iPhone e iPad, l'app aggiunta alla
schermata Home. Gli avvisi passano dai servizi di Google, Apple o Mozilla, ma partono vuoti: il testo lo legge il
dispositivo dal tuo server.

Per una protezione in più davanti
alla password puoi attivare [Cloudflare Access](https://developers.cloudflare.com/cloudflare-one/policies/access/),
lasciando libero il percorso `/media/*`, da cui Instagram scarica le foto.

## Collegare gli account

La pagina **Account** guida passo per passo. Le credenziali sono tue: non c'è nessun server nostro in mezzo.

- **Google:** crei un'app nella tua console Google Cloud. Pubblicala, altrimenti l'accesso scade ogni 7 giorni.
- **Instagram:** serve un account professionale e un'app Meta. Serve anche il tunnel.

## Sicurezza

L'agente legge testi scritti da altri, che possono contenere istruzioni ostili. Per questo le difese
stanno nel codice e non nel prompt:

- Le azioni che scrivono chiedono conferma, e la descrizione dell'elemento viene letta dal servizio.
- Dopo aver letto dati privati, gli indirizzi web composti dal modello chiedono conferma.
- La lettura di pagine non può raggiungere la rete di casa.
- I token sono cifrati con una chiave tenuta in un file separato dal database.

«Non chiedere più» toglie la conferma a quell'azione in tutti gli incarichi: per le email è sconsigliato.

I dati stanno in `~/.local/share/openbot`. Per un backup completo copia tutta la cartella, che contiene
anche la chiave. Se perdi la password o un dispositivo:

```bash
~/.local/bin/openbot reset-password   # scollega tutti i dispositivi e stampa un nuovo codice
```

## Sviluppo

```bash
(cd web && npm install && npm run build)
cargo run                 # server su 127.0.0.1:7777
cd web && npm run dev     # interfaccia con ricaricamento automatico
cargo test                # usa servizi simulati, non serve un modello
```

Scelte, struttura e cose ancora da fare sono nel [piano](docs/PIANO.md).

## Licenza

[MIT](LICENSE)
