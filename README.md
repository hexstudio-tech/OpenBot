# OpenBot

Un agente IA personale che gira sul tuo computer, con i tuoi modelli. Gli affidi un incarico dal
telefono, lui lavora con i tuoi account e **ti chiede conferma prima di inviare, pubblicare o
modificare qualcosa**.

![Un'email da approvare su desktop e un post da approvare su telefono](docs/schermate.png)

Le richieste da approvare sono i moduli gialli. Mostrano esattamente cosa partirà, si possono
correggere, e aspettano anche se chiudi il browser o riavvii il server.

> **Beta.** Il ciclo completo è provato con llama.cpp e Ollama, un server MCP pubblico e un tunnel
> Cloudflare temporaneo. Google, Instagram, Gokapi, Figma e l'indirizzo fisso di Cloudflare sono provati solo
> con servizi simulati: servono ancora prove con account reali. vLLM usa la stessa API di llama.cpp, ma non è
> stato provato.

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

Scarica il file per il tuo sistema dall'[ultima versione](https://github.com/hexstudio-tech/OpenBot/releases/latest) e aprilo.

| Sistema | File | La prima volta |
| --- | --- | --- |
| **macOS** 11 o successivo, Apple Silicon e Intel | `OpenBot-macos.zip` | Apri OpenBot, poi Impostazioni di Sistema → Privacy e sicurezza → «Apri comunque» |
| **Windows** 10 e 11 | `openbot-windows-x86_64.exe` | «Ulteriori informazioni» → «Esegui comunque» |
| **Linux** x86_64 | `openbot-linux-x86_64.tar.gz` | Estrai e apri `openbot`. Se il tuo gestore di file non lo avvia, scrivi `./openbot` nel terminale |
| **Linux** ARM, per esempio Raspberry Pi a 64 bit | `openbot-linux-aarch64.tar.gz` | Come sopra |

L'avviso di macOS e Windows compare perché i programmi non sono firmati con un certificato a pagamento. I file
sono compilati da GitHub a partire da questo codice.

Si apre il browser con la **configurazione guidata**: password, indirizzo per usarlo da fuori, modello, account,
altri dispositivi. Ogni passo si può saltare e rifare dalle Impostazioni, dove trovi anche l'avvio con il computer,
gli aggiornamenti e lo spegnimento.

Se non hai ancora un modello, installa [Ollama](https://ollama.com/download): poi lo scarichi da OpenBot. Vengono
trovati da soli anche llama.cpp (porta 8080) e vLLM (porta 8000).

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

In Impostazioni → Accesso, o nel primo passo della configurazione, premi **Accedi a Cloudflare** e scegli il
dominio. Si fa una volta sola: OpenBot crea il tunnel e l'indirizzo, per esempio `openbot.iltuodominio.it`, e li
riattiva a ogni avvio. Da tutti i dispositivi entri con la stessa password.

**Serve un dominio gestito da Cloudflare**: il piano gratuito basta, il dominio no. Senza, Cloudflare offre solo
indirizzi temporanei, che non richiedono account ma cambiano a ogni avvio.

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
- **Instagram:** serve un account professionale e un'app Meta. Serve anche l'accesso da fuori.
- **Gokapi:** indirizzo del tuo server e chiave API. Poi alleghi un file e chiedi «condividilo per tre giorni».
- **Figma:** un token personale. Figma non permette di creare livelli dall'esterno, quindi le schermate disegnate
  da OpenBot entrano nei tuoi file con un piccolo plugin, incluso e spiegato nella pagina.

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
contiene anche la chiave. Se dimentichi la password, sul computer su cui gira OpenBot:

```bash
# Linux
~/.local/share/openbot/bin/openbot reset-password
# macOS
~/Library/"Application Support"/OpenBot/bin/openbot reset-password
# Windows, in PowerShell
& "$env:LOCALAPPDATA\OpenBot\bin\openbot.exe" reset-password
```

## Sviluppo

Servono [Rust](https://rustup.rs), Node 22 o successivo e un compilatore C. Su Linux `scripts/install.sh` compila e
avvia OpenBot come servizio.

```bash
(cd web && npm install && npm run build)
cargo run                 # server su 127.0.0.1:7777
cd web && npm run dev     # interfaccia con ricaricamento automatico
cargo test                # usa servizi simulati, non serve un modello
```

Scelte, struttura e cose ancora da fare sono nel [piano](docs/PIANO.md).

## Licenza

[MIT](LICENSE)
