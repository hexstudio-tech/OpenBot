# Piano di RustDot

## 1. Che cosa costruiamo

Un agente IA personale che gira sul tuo computer, con modelli locali o con i tuoi abbonamenti. Gli affidi un incarico dal
telefono o da qualsiasi browser, lui lavora usando i tuoi account e si ferma a chiedere conferma
prima di inviare, pubblicare o modificare qualcosa.

**Il ciclo che deve funzionare dall'inizio alla fine**

1. Scrivo dal telefono: «Rispondi a Marta e proponi giovedì alle 15».
2. Il computer di casa cerca la mail, controlla il calendario, scrive la risposta.
3. Sul telefono compare la mail pronta. La correggo o la approvo.
4. Parte. Se nel frattempo ho chiuso il browser o il server è ripartito, non si è perso niente.

## 2. Cosa esiste già

| Progetto | Cosa fa | Cosa manca rispetto al nostro obiettivo |
| --- | --- | --- |
| Foundable («Ted») | Crea e gestisce piccole attività: 36 integrazioni, social, conferma prima di pubblicare | Servizio chiuso, 0-200 $/mese, i dati stanno da loro |
| OSAgent, Holon, ZeroClaw, goose | Agenti locali in Rust | Dalle ricerche non risultano Gmail e social già integrati |
| SelfAgent | Agente locale con Gmail | Python, usa la password per le app |
| Open WebUI | Interfaccia per modelli locali | È una chat, non un agente che lavora da solo |
| CopilotKit/OpenBot | Collaboratori IA self-hosted | Più pesante (anche Kubernetes) e aveva il nostro stesso nome: per questo il progetto ora si chiama RustDot |

Il confronto si basa su schede e README, non su prove dirette. Lo spazio libero è la combinazione:
un solo eseguibile, modelli locali, account personali, approvazioni dal telefono.

## 3. Scelte e motivi

| Scelta | Perché | Alternativa scartata |
| --- | --- | --- |
| **Rust, un solo eseguibile** (axum + tokio) | Poca RAM, che serve ai modelli. Niente da installare a parte il file | Go: equivalente, ma Rust era la richiesta |
| **SQLite incluso** | Un utente, un file, backup con una copia | Postgres: un servizio in più senza vantaggi |
| **Interfaccia React + TypeScript + Tailwind, compilata dentro l'eseguibile** | Node serve solo a chi compila | Next.js: richiederebbe un server Node acceso |
| **WebSocket** | I tunnel rapidi di Cloudflare non supportano gli SSE | SSE, polling |
| **API nativa per Ollama, API OpenAI per llama.cpp e vLLM** | Sotto i 24 GB di VRAM Ollama parte con 4k token di contesto e taglia il resto. `num_ctx` si imposta solo con l'API nativa | Solo API OpenAI: meno codice, ma con Ollama l'agente perderebbe pezzi |
| **Ogni servizio nel suo dialetto** (Claude Messages, OpenAI Responses, chat completions) | Solo così si usano la memoria dei token già letti e il ragionamento firmato | Un solo dialetto compatibile: più semplice, ma si paga tutto ogni volta |
| **Abbonamenti solo per vie permesse**: accesso ufficiale di ChatGPT, chiave di OpenCode, il Claude Code dell'utente | Altri modi copiano le credenziali di programmi altrui e fanno chiudere gli account | Riusare i token di Claude.ai |
| **Azioni pronte senza modello** | Leggere la posta non richiede ragionamento: costa zero token | Passare sempre dal modello |
| **Strumenti scelti in base alla richiesta**, aggiunti e mai tolti | In una prova con 23 strumenti, una richiesta semplice è passata da 3022 a 1126 token. Toglierli farebbe rileggere tutto | Inviarli sempre tutti |
| **Tailscale Funnel per chi non ha un dominio** | Indirizzo fisso e gratuito, e il telefono non installa niente | Un dominio gratuito di terzi: meno affidabile |
| **OAuth con credenziali dell'utente** | Nessun nostro server in mezzo. Google richiede verifiche costose a chi distribuisce credenziali condivise | Un'app OAuth nostra |
| **`cloudflared` gestito da RustDot**, con un accesso tutto suo | Si fa tutto dall'interfaccia e gli altri tunnel dell'utente non vengono toccati | Uno script e un servizio di sistema: passa dal terminale e non funziona su Windows |
| **Interfaccia nel browser anche sul computer** | Un solo programma per tutti i sistemi, uguale dal telefono | Electron o Tauri: un pacchetto in più da mantenere per ogni sistema |
| **Plugin nostro per disegnare in Figma** | L'API REST non crea livelli e il server MCP di Figma accetta solo i client del suo catalogo | Solo lettura |
| **MCP per tutto il resto** | Notion, Slack, GitHub e altri pubblicano server MCP: un solo client li copre | Scrivere un connettore per ogni servizio |

## 4. Struttura

```text
 telefono / PC ──https──> Cloudflare o Tailscale ──> 127.0.0.1:7777
                                                     │
 ┌───────────────────────── rustdot (un processo) ───┴─────────────────┐
 │ api.rs serve.rs auth.rs   HTTP, WebSocket, interfaccia, accesso     │
 │ agent.rs history.rs       modello → strumenti → conferma → modello  │
 │ actions.rs                azioni pronte, senza modello              │
 │ llm/                      un file per ogni dialetto, elenco servizi │
 │ chatgpt.rs                accesso con il piano ChatGPT              │
 │ tools/                    web, memoria, Google, Instagram, Gokapi,  │
 │                           Figma, automazioni, MCP                   │
 │ oauth.rs                  collegamento account e rinnovo dei token  │
 │ services.rs               servizi con una chiave, file allegati     │
 │ engine.rs hardware.rs     motori avviati da RustDot, componenti     │
 │ library.rs download.rs    ricerca dei modelli, scaricamento         │
 │ skills.rs skills.md       abilità: metodi pronti per i lavori       │
 │ voice.rs                  dettatura e lettura ad alta voce          │
 │ settings.rs               impostazioni, modelli, preferenze         │
 │ tunnel.rs tunnel/         indirizzo pubblico: Cloudflare, Tailscale │
 │ power.rs                  sospensione e risveglio dalla rete        │
 │ system.rs                 differenze tra Linux, macOS e Windows     │
 │ scheduler.rs              automazioni                               │
 │ push.rs                   notifiche ai dispositivi                  │
 │ db.rs                     SQLite, token cifrati                     │
 └─────────────────────────────────────────────────────────────────────┘
```

### Ciclo di un incarico

```text
 in coda ─> al lavoro ─> finito
              │  ▲
              ▼  │ approvi, modifichi o rifiuti
           aspetta te
```

Lo stato sta tutto nel database, mai solo in memoria. Un'approvazione può arrivare dopo tre giorni e
due riavvii. Se il server cade durante un invio, l'azione viene segnata come «esito sconosciuto» e
**non** viene ripetuta da sola: meglio chiedere che mandare due volte la stessa mail.

## 5. Sicurezza

L'agente legge testi scritti da altri (mail, pagine, commenti) e può agire a nome tuo. Una mail può
contenere istruzioni ostili, e nessun prompt lo risolve. Le difese stanno quindi nel codice:

| Rischio | Difesa |
| --- | --- |
| Una mail convince il modello a inviare o pubblicare | Ogni azione che scrive chiede conferma. Vedi esattamente ciò che partirà |
| Dati portati fuori con un indirizzo costruito apposta | Se la conversazione contiene dati privati, gli indirizzi mai comparsi prima chiedono conferma. Le immagini esterne sono bloccate (CSP) |
| Istruzioni ostili salvate in memoria o nelle automazioni | Dopo aver letto contenuti esterni serve conferma per memorizzare. Le automazioni la chiedono sempre |
| L'agente usato per raggiungere la rete di casa | La lettura di pagine rifiuta gli indirizzi privati, anche dopo un redirect |
| Qualcuno trova l'indirizzo pubblico | Password Argon2, tentativi limitati, cookie HttpOnly, controllo dell'origine |
| Qualcuno configura il server prima di te | Il primo accesso richiede un codice, che conosce solo chi apre RustDot sul computer |
| Copia del database in mani sbagliate | Token cifrati con una chiave in un file separato |

Limite dichiarato: chi controlla il tuo utente sul computer controlla anche RustDot.

## 6. Cosa entra nella beta

- Accesso, incarichi in tempo reale, approvazioni modificabili, interruzione e ripresa
- Ollama, llama.cpp, vLLM, AirLLM e qualunque server compatibile OpenAI, con rilevamento automatico
- ChatGPT, OpenCode Go, Claude Code, Kimi Code, Anthropic, OpenAI, Gemini, OpenRouter, Kimi, GLM, Qwen, DeepSeek
- Scelta guidata del modello in base ai componenti, libreria, scaricamento che si ferma
- Abilità modificabili, automazioni create parlando, dettatura e lettura ad alta voce
- Azioni pronte e automazioni senza modello, consumo di token visibile
- Indirizzo fisso con o senza dominio, computer sempre sveglio o svegliato dalla rete
- **Google**: Gmail (cercare, leggere, inviare, riordinare), Calendar, YouTube (canale, video, commenti)
- **Instagram**: profilo, post, commenti, pubblicazione di foto caricate dal telefono
- **MCP** via HTTP, ricerca e lettura web, memoria, automazioni
- Interfaccia per telefono e desktop, chiara e scura
- **Gokapi** per condividere file, **Figma** per leggere, commentare e disegnare schermate
- Configurazione guidata, accesso a Cloudflare dall'interfaccia, indirizzo fisso sul proprio dominio
- Temi, colori, disposizione, pagina iniziale, carattere dell'assistente, CSS personale, profilo esportabile
- Windows, macOS (Apple Silicon e Intel) e Linux, con avvio automatico e aggiornamenti dall'interfaccia

### Cosa resta fuori, e perché

| Escluso | Motivo | Quando |
| --- | --- | --- |
| Facebook, LinkedIn, TikTok, X | Ognuno richiede un'app sviluppatore e una revisione. X è a pagamento | Dopo che Google e Instagram hanno retto l'uso reale |
| Caricare video su YouTube, reel | Servono caricamenti a blocchi di file grandi | Prossima aggiunta consigliata |
| Siti, pagamenti, telefono (Foundable) | Sono altri prodotti | Da valutare |
| Firma a pagamento per macOS e Windows | Costa ogni anno. Senza, il sistema avvisa alla prima apertura | Se il progetto trova utenti |
| Accesso OAuth ai server MCP | Per ora solo con chiave | Prossima aggiunta |
| Scorciatoie da tastiera e aspetto diverso per ogni dispositivo | Poco utili finché l'interfaccia ha quattro sezioni | Se richiesti |
| Più utenti | Cambia permessi e modello dei dati | Solo se serve |
| Comandi sul computer, controllo del browser | Alzano molto il rischio: serve una sandbox | Versione dedicata |

## 7. Valutazione critica del piano

- **Il limite vero è il modello.** Un 3B sceglie male tra venti strumenti. Per questo il modello riceve
  solo gli strumenti utili alla richiesta, può attivarne altri, e ognuno si può spegnere. Consigliato: da 8B in su con
  supporto agli strumenti.
- **Collegare Google la prima volta richiede vari passaggi** nella console. È il prezzo di non
  passare da un nostro server. L'interfaccia guida passo per passo.
- **In modalità «Test» Google fa scadere l'accesso dopo 7 giorni.** Bisogna portare l'app «In
  produzione» e accettare l'avviso «app non verificata».
- **Instagram funziona solo con account professionali** (Business o Creator) e deve poter scaricare
  l'immagine da un indirizzo pubblico: senza tunnel non si pubblica.
- **La ricerca web senza chiavi è fragile**: DuckDuckGo può bloccarla. Si può indicare un proprio SearXNG.
- **Il computer deve restare acceso**, o essere svegliato da un altro dispositivo della stessa rete. Le automazioni perse durante lo spegnimento partono una volta
  sola alla riaccensione.

## 8. Fasi

- [x] Nucleo: database, accesso, client dei modelli, ciclo dell'agente con approvazioni
- [x] Strumenti: web, memoria, Google, Instagram, MCP, automazioni
- [x] Interfaccia per telefono e desktop
- [x] Prove con servizi simulati, con modelli locali veri, nel browser e attraverso Cloudflare
- [ ] Prova con account Google e Instagram reali
- [x] Notifiche push quando serve una conferma
- [x] Configurazione guidata, Cloudflare dall'interfaccia, Gokapi, Figma, personalizzazione
- [x] Versioni per Windows e macOS, provate in CI
- [x] Abbonamenti, servizi a chiave, azioni senza modello, Tailscale, sospensione
- [ ] Prova con Cloudflare (indirizzo fisso), Tailscale, Gokapi e Figma reali
- [ ] Prova con un piano ChatGPT, OpenCode Go e chiavi API reali, e di Wake-on-LAN su un computer vero

## 9. Versione 0.4.0

### Problemi segnalati

| # | Problema | Causa | Soluzione |
| --- | --- | --- | --- |
| 1 | La scelta del modello non guida | Tre nomi fissi, nessuna idea del computer | Componenti letti dal computer e correggibili, tre scelte pronte per taglia, giudizio su ogni modello |
| 2 | Si può usare solo ciò che è già avviato | RustDot cerca server, non ne avvia | Motore a scelta: Ollama, llama.cpp avviato da RustDot, vLLM, AirLLM |
| 3 | Lo scaricamento non si ferma e mostra un avanzamento falso | Nessuna interruzione, percentuale del singolo file | Interruzione vera, byte totali letti dal manifesto, fasi, controllo finale |
| 4 | Non si sa da dove arrivano i modelli | Una sola fonte, non detta | Libreria di Ollama, Unsloth e tutto Hugging Face, con la fonte sempre scritta |
| 5 | Il contesto è un numero senza significato | Solo un suggerimento | Usi coperti da ogni valore e memoria che occupa |
| 6 | Mancano Qwen, Kimi, GLM, DeepSeek | Non previsti | Abbonamento e chiave API, con le regole di ogni piano |
| 7 | Strumenti difficili da scegliere | Un elenco lungo di moduli | Catalogo a schede, con servizi pronti da aggiungere |
| 8 | Il modello riparte ogni volta da zero | Solo strumenti, nessun metodo | Abilità: procedure pronte che entrano quando servono, modificabili |
| 9 | Le automazioni sono difficili da scrivere | Solo un modulo; nella chat un cron che i modelli piccoli sbagliano | Conversazione nella pagina, orari in parole, strumenti per leggerle, cambiarle e provarle |
| 10 | Manca la voce | Non prevista | Dettatura da correggere e lettura delle risposte, sul computer, senza servizi esterni |

### Decisioni

- **Il motore parte quando serve.** Come per un computer da svegliare: la prima richiesta lo avvia e aspetta.
  Così la memoria video resta libera e non c'è un altro servizio da tenere d'occhio.
- **AirLLM è l'ultima scelta, non la prima.** Rilegge il modello dal disco per ogni parola. Se il modello entra
  nella RAM, llama.cpp è molto più veloce. L'interfaccia lo dice prima di installarlo.
- **I modelli senza strumenti** usano lo stesso protocollo testuale di Claude Code.
- **Gli abbonamenti hanno regole diverse.** Kimi ammette altri programmi che dicono chi sono. GLM e Qwen li
  limitano a un elenco in cui RustDot non c'è: si possono collegare, ma l'avviso viene prima della chiave.
- **React Bits non entra nel codice.** La sua licenza vieta di ridistribuire i componenti, anche adattati, e
  questo progetto è MIT. Gli effetti utili sono scritti da capo in CSS e rispettano «riduci il movimento».
- **La voce è fatta di due parti separate.** Chi vuole solo dettare non scarica le voci. Il testo dettato passa
  sempre dal riquadro, così un errore si corregge prima che diventi un incarico.
- **Gli orari delle automazioni sono parole, non cron.** Il modello sceglie «ogni settimana» e un giorno; il cron lo
  scrive il codice.

### Stato

I dieci punti sono scritti. Che cosa è provato davvero e che cosa solo simulato è nella tabella del
[README](../README.md#che-cosa-è-provato). Restano da fare, in ordine di utilità:

- [ ] Una conversazione intera con llama.cpp installato da RustDot, e le installazioni di vLLM e AirLLM
- [ ] Dettatura e lettura con i programmi veri: qualità e tempi in italiano
- [ ] Chiavi vere di Kimi, GLM, Qwen e DeepSeek, e un accesso ChatGPT riuscito
- [ ] Un'automazione creata parlando con modelli locali di varie dimensioni
- [ ] Interfaccia in altre lingue
