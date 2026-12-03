# RustDot

Un agente IA personale che gira sul tuo computer, con modelli locali o con i tuoi abbonamenti. Gli affidi un incarico dal
telefono, lui lavora con i tuoi account e **ti chiede conferma prima di inviare, pubblicare o
modificare qualcosa**.

![Un'email da approvare su desktop e un post da approvare su telefono](docs/schermate.png)

Le richieste da approvare sono i moduli gialli. Mostrano esattamente cosa partirà, si possono
correggere, e aspettano anche se chiudi il browser o riavvii il server.

> **Beta.** Il ciclo completo è provato con llama.cpp e Ollama, un server MCP pubblico e un tunnel
> Cloudflare temporaneo, e con Claude Code su un account vero. Google, Instagram, Gokapi, Figma, gli indirizzi
> fissi di Cloudflare e Tailscale, il risveglio dalla rete, l'accesso con ChatGPT e i servizi a chiave sono provati
> solo con servizi simulati: servono ancora prove con account reali. vLLM usa la stessa API di llama.cpp, ma non
> è stato provato.

## Cosa sa fare

| | Da solo | Dopo la tua conferma |
| --- | --- | --- |
| **Gmail** | Cerca e legge | Invia, risponde, archivia, cestina |
| **Google Calendar** | Legge gli impegni | Crea impegni e invita persone |
| **YouTube** | Statistiche, video, commenti | Risponde ai commenti, cambia titoli e descrizioni |
| **Instagram** | Profilo, post, commenti | Pubblica foto, risponde ai commenti |
| **Gokapi** | Elenca i file condivisi | Carica un file e crea il link, lo elimina |
| **Figma** | Legge progetti e commenti, esporta immagini, disegna schermate | Risponde ai commenti |
| **Web** | Cerca e legge pagine | |
| **Automazioni** | Le esegue all'ora stabilita | Le crea a partire da una frase |
| **Altri servizi** | | Qualunque server MCP via HTTP |

Ogni permesso si può cambiare: chiede sempre, non chiede mai, spento.

## Installazione

Scarica il file per il tuo sistema dall'[ultima versione](https://github.com/hexstudio-tech/RustDot/releases/latest) e aprilo.

| Sistema | File | La prima volta |
| --- | --- | --- |
| **macOS** 11 o successivo, Apple Silicon e Intel | `RustDot-macos.zip` | Apri RustDot, poi Impostazioni di Sistema → Privacy e sicurezza → «Apri comunque» |
| **Windows** 10 e 11 | `rustdot-windows-x86_64.exe` | «Ulteriori informazioni» → «Esegui comunque» |
| **Linux** x86_64 | `rustdot-linux-x86_64.tar.gz` | Estrai e apri `rustdot`. Se il tuo gestore di file non lo avvia, scrivi `./rustdot` nel terminale |
| **Linux** ARM, per esempio Raspberry Pi a 64 bit | `rustdot-linux-aarch64.tar.gz` | Come sopra |

L'avviso di macOS e Windows compare perché i programmi non sono firmati con un certificato a pagamento. I file
sono compilati da GitHub a partire da questo codice.

Dalla prima apertura RustDot compare anche tra le app di Windows e Linux: per riaprirlo cercalo nel menù.

Si apre il browser con la **configurazione guidata**: password, indirizzo per usarlo da fuori, modello, account,
altri dispositivi. Ogni passo si può saltare e rifare dalle Impostazioni, dove trovi anche l'avvio con il computer,
gli aggiornamenti e lo spegnimento.

Se non hai ancora un modello, installa [Ollama](https://ollama.com/download): poi lo scarichi da RustDot. Vengono
trovati da soli anche llama.cpp (porta 8080) e vLLM (porta 8000).

### Abbonamenti e chiavi

In Impostazioni → Modello scegli dove gira il modello. Si può cambiare quando vuoi, anche a metà di un incarico.

| | Come si collega |
| --- | --- |
| **ChatGPT** | «Continua con ChatGPT»: usa il tuo piano attraverso l'[accesso ufficiale per i programmi open source](https://developers.openai.com/siwc/token-sharing-open-source/sign-in) |
| **OpenCode Go** | Con la chiave del tuo account |
| **Claude** (abbonamento) | Attraverso [Claude Code](https://code.claude.com/docs/en/setup), se è installato e ci hai già fatto l'accesso |
| **Anthropic, OpenAI, Google Gemini, OpenRouter** | Con una chiave API, a consumo |

Anthropic [non permette alle altre app](https://code.claude.com/docs/en/legal-and-compliance) di offrire l'accesso
a Claude.ai. RustDot non lo fa e non vede le tue credenziali: avvia il programma che hai già. Le regole possono
cambiare, quindi la strada più sicura nel tempo è una chiave API.

**Meno token.** I pulsanti «Guarda subito» leggono posta, agenda, commenti e file senza modello. Un'automazione
può partire da quei dati e chiamare il modello solo se c'è qualcosa di nuovo. Al modello arrivano solo gli strumenti
che servono alla richiesta, e le conversazioni crescono in modo che i servizi riusino la parte già letta. Il consumo
è in Impostazioni → Modello.

### Modelli locali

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

In Impostazioni → Accesso, o nel primo passo della configurazione, scegli come avere un indirizzo fisso. Si fa una
volta sola: RustDot lo riattiva a ogni avvio, e da tutti i dispositivi entri con la stessa password.

- **Non hai un dominio:** con un account [Tailscale](https://tailscale.com/pricing) gratuito ottieni un indirizzo
  che finisce per `ts.net`, aperto a tutti i browser con [Funnel](https://tailscale.com/kb/1223/funnel). Su Linux
  RustDot usa una copia tutta sua, senza installare niente. Su macOS e Windows serve l'app di Tailscale. Gli altri
  dispositivi dello stesso account possono raggiungere anche i programmi attivi sul computer: usa un account solo tuo.
- **Hai un dominio su Cloudflare:** accedi, scegli il dominio e ottieni per esempio `rustdot.iltuodominio.it`.
- **Vuoi solo provare:** un indirizzo temporaneo non richiede account, ma cambia a ogni avvio.

**Se il computer va in sospensione** non riceve niente, e da internet nessuno può svegliarlo. Ci sono due rimedi:

- in Impostazioni → Sistema attiva «Non far dormire il computer»;
- tieni RustDot su un dispositivo piccolo sempre acceso, per esempio un Raspberry Pi, e indica lì come modello il
  server del computer grande. Con «Sveglialo quando serve» lo accende dalla rete (Wake-on-LAN) quando arriva una
  richiesta.

Sul telefono scegli «Aggiungi a schermata Home» per usarlo come un'app.

**Notifiche.** In Impostazioni → Notifiche le attivi su ogni dispositivo: arrivano quando una richiesta aspetta la
tua conferma, anche a RustDot chiuso. Serve un indirizzo https fisso e, su iPhone e iPad, l'app aggiunta alla
schermata Home. Gli avvisi passano dai servizi di Google, Apple o Mozilla, ma partono vuoti: il testo lo legge il
dispositivo dal tuo server.

Con un dominio su Cloudflare, per una protezione in più davanti alla password puoi attivare [Cloudflare Access](https://developers.cloudflare.com/cloudflare-one/policies/access/),
lasciando libero il percorso `/media/*`, da cui Instagram scarica le foto.

## Collegare gli account

La pagina **Account** guida passo per passo. Le credenziali sono tue: non c'è nessun server nostro in mezzo.

- **Google:** crei un'app nella tua console Google Cloud. Pubblicala, altrimenti l'accesso scade ogni 7 giorni.
- **Instagram:** serve un account professionale e un'app Meta. Serve anche l'accesso da fuori.
- **Gokapi:** indirizzo del tuo server e chiave API. Poi alleghi un file e chiedi «condividilo per tre giorni».
- **Figma:** un token personale. Figma non permette di creare livelli dall'esterno, quindi le schermate disegnate
  da RustDot entrano nei tuoi file con un piccolo plugin, incluso e spiegato nella pagina.

## Personalizzarlo

In Impostazioni, e ogni modifica si vede subito su tutti i dispositivi:

- **Aspetto:** sette temi chiari e scuri, ogni singolo colore, carattere, dimensioni, angoli, spaziatura, immagine
  di sfondo, CSS personale. Se un colore rende illeggibile il testo, te lo dice.
- **Disposizione:** menu a sinistra, a destra o in alto, in basso o in alto sul telefono, quali voci e in che
  ordine, blocchi della pagina iniziale, scorciatoie alle richieste che fai spesso.
- **Assistente:** nome, carattere, istruzioni sempre valide, numero massimo di passaggi.

In Sistema puoi esportare il profilo e importarlo altrove. Se una modifica rende l'interfaccia inutilizzabile,
apri `/?base`: ignora le tue scelte finché non le correggi.

## Sicurezza

L'agente legge testi scritti da altri, che possono contenere istruzioni ostili. Per questo le difese
stanno nel codice e non nel prompt:

- Le azioni che scrivono chiedono conferma, e la descrizione dell'elemento viene letta dal servizio.
- Dopo aver letto dati privati, gli indirizzi web composti dal modello chiedono conferma.
- La lettura di pagine non può raggiungere la rete di casa.
- I token sono cifrati con una chiave tenuta in un file separato dal database.

«Non chiedere più» toglie la conferma a quell'azione in tutti gli incarichi: per le email è sconsigliato.

Se perdi un dispositivo, cambia la password in Impostazioni → Accesso: tutti gli altri vengono scollegati.

I dati stanno in una cartella sola, indicata in Impostazioni → Sistema. Per un backup completo copiala tutta:
contiene anche la chiave. Se dimentichi la password, sul computer su cui gira RustDot:

```bash
# Linux
~/.local/share/rustdot/bin/rustdot reset-password
# macOS
~/Library/"Application Support"/RustDot/bin/rustdot reset-password
# Windows, in PowerShell
& "$env:LOCALAPPDATA\RustDot\bin\rustdot.exe" reset-password
```

## Sviluppo

Servono [Rust](https://rustup.rs), Node 22 o successivo e un compilatore C. Su Linux `scripts/install.sh` compila e
avvia RustDot come servizio.

```bash
(cd web && npm install && npm run build)
cargo run                 # server su 127.0.0.1:7777
cd web && npm run dev     # interfaccia con ricaricamento automatico
cargo test                # usa servizi simulati, non serve un modello
```

Scelte, struttura e cose ancora da fare sono nel [piano](docs/PIANO.md).

## Licenza

[MIT](LICENSE)

RustDot è un progetto indipendente, scritto in Rust. Non è legato al progetto Rust né alla Rust Foundation.
