# RustDot

[English](README.en.md)

Un agente IA personale che gira sul tuo computer, con modelli locali o con i tuoi abbonamenti. Gli affidi un
incarico dal telefono, scrivendo o a voce. Lui lavora con i tuoi account e **ti chiede conferma prima di inviare,
pubblicare o modificare qualcosa**.

![Un'email da approvare sul computer e un post da approvare sul telefono](docs/schermate.png)

Le richieste da approvare sono i moduli gialli. Mostrano esattamente che cosa partirà, si possono correggere, e
aspettano anche se chiudi il browser o riavvii il computer.

**Indice:** [cosa sa fare](#cosa-sa-fare) · [installazione](#installazione) · [scegliere il modello](#scegliere-il-modello) ·
[strumenti](#strumenti) · [abilità](#abilità) · [automazioni](#automazioni) · [voce](#voce) ·
[da fuori casa](#usarlo-da-fuori-casa) · [aspetto](#personalizzarlo) · [sicurezza](#sicurezza) ·
[problemi](#se-qualcosa-non-va) · [che cosa è provato](#che-cosa-è-provato) · [sviluppo](#sviluppo)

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
| **Automazioni** | Le esegue all'ora stabilita | Le crea, le cambia e le prova parlando con te |
| **Altri servizi** | | Qualunque server MCP via HTTP |

Ogni permesso si può cambiare: chiede sempre, non chiede mai, spento.

## Installazione

Scarica il file per il tuo sistema dall'[ultima versione](https://github.com/hexstudio-tech/RustDot/releases/latest)
e aprilo.

| Sistema | File | La prima volta |
| --- | --- | --- |
| **macOS** 11 o successivo, Apple Silicon e Intel | `RustDot-macos.zip` | Apri RustDot, poi Impostazioni di Sistema → Privacy e sicurezza → «Apri comunque» |
| **Windows** 10 e 11 | `rustdot-windows-x86_64.exe` | «Ulteriori informazioni» → «Esegui comunque» |
| **Linux** x86_64 | `rustdot-linux-x86_64.tar.gz` | Estrai e apri `rustdot`. Se il tuo gestore di file non lo avvia, scrivi `./rustdot` nel terminale |
| **Linux** ARM, per esempio Raspberry Pi a 64 bit | `rustdot-linux-aarch64.tar.gz` | Come sopra |

L'avviso di macOS e Windows compare perché i programmi non sono firmati con un certificato a pagamento. I file sono
compilati da GitHub a partire da questo codice.

Dopo la prima apertura RustDot compare tra le app di Windows e Linux: per riaprirlo cercalo nel menù.

### Il primo accesso

Si apre il browser con la **configurazione guidata**: password, indirizzo per usarlo da fuori, modello, strumenti,
altri dispositivi. Ogni passo si può saltare e rifare dalle Impostazioni.

**Il codice di configurazione** serve solo la prima volta, per scegliere la password. Prova che sei davanti al
computer di RustDot: senza, chiunque trovasse l'indirizzo per primo potrebbe scegliere la password al posto tuo. Se
apri RustDot dal menù delle app non devi scriverlo, perché la pagina lo ha già.

## Scegliere il modello

In Impostazioni → Modello scegli dove gira. Puoi cambiare quando vuoi, anche a metà di un incarico.

### Su questo computer

Quello che scrivi e i dati dei tuoi account non escono di casa.

RustDot legge scheda video, RAM, processore e spazio libero. Se sbaglia, o se il modello girerà su un altro
computer, li correggi tu. Da lì propone tre scelte (leggera, equilibrata, più capace) e dice per ogni modello se sarà
veloce, lento o se non entra. È una stima calcolata dalle memorie, non una misura.

| Programma | Quando sceglierlo |
| --- | --- |
| **[Ollama](https://ollama.com/download)** | Se lo hai già, o se lo usi anche con altre app. Va installato a parte |
| **[llama.cpp](https://github.com/ggml-org/llama.cpp)** | La scelta consigliata se parti da zero: lo installa e lo avvia RustDot, e divide il modello tra scheda video e RAM |
| **[vLLM](https://github.com/vllm-project/vllm)** | Molte richieste insieme. Solo Linux con NVIDIA, e il modello deve stare tutto nella scheda video |
| **[AirLLM](https://github.com/lyogavin/airllm)** | Modelli più grandi della tua memoria, solo con NVIDIA. Li rilegge dal disco a ogni parola: anche minuti per una frase |

I motori avviati da RustDot partono alla prima richiesta e si chiudono dopo 15 minuti, così la memoria torna libera.
Un server già acceso viene trovato da solo, oppure lo indichi con il suo indirizzo.

**Altri modelli.** Puoi cercare tra quelli di [Unsloth](https://huggingface.co/unsloth), in tutto Hugging Face o nella
libreria di Ollama. Di ogni versione vedi peso, giudizio e pagina con la licenza. Durante lo scaricamento vedi da
dove arriva e quanto manca. «Interrompi» lo ferma davvero; con llama.cpp, se lo fai ripartire, riprende da dove era.

Il modello deve saper usare gli strumenti («tool calling»): RustDot avvisa quando non è così. I modelli da 3 miliardi
di parametri bastano per le ricerche, ma sbagliano spesso negli incarichi con più passaggi.

### Quanto contesto serve

Il contesto è quanto il modello tiene a mente: la richiesta, gli strumenti, i testi letti e la risposta. Si misura in
token, circa tre quarti di parola. Quando è pieno, i messaggi più vecchi vengono dimenticati. Più è grande, più
memoria occupa.

La pagina dice quali usi copre ogni valore (domande veloci, posta e calendario, ricerche e documenti, lavori lunghi),
quanta memoria costa e quale conviene sul tuo computer.

### Abbonamenti e chiavi

Con un servizio esterno, le richieste e i dati che servono per svolgerle passano da lì.

| Servizio | Abbonamento | Chiave API, a consumo |
| --- | --- | --- |
| **OpenAI** | ChatGPT, con l'[accesso ufficiale per i programmi open source](https://developers.openai.com/siwc/token-sharing-open-source/sign-in) | Sì |
| **Anthropic** | Attraverso [Claude Code](https://code.claude.com/docs/en/setup), se è installato e ci hai già fatto l'accesso | Sì |
| **Kimi** | Attraverso Kimi Code, oppure con la chiave dell'abbonamento | Sì |
| **GLM** | Chiave del Coding Plan, con i limiti qui sotto | Sì |
| **Qwen** | Chiave del Coding Plan, con i limiti qui sotto, o del Token Plan | Sì |
| **DeepSeek** | Non esiste | Sì |
| **OpenCode Go** | Con la chiave del tuo account | |
| **Google Gemini, OpenRouter** | | Sì |

Ogni piano ha le sue regole, che possono cambiare:

- **GLM Coding Plan** vale [solo nei programmi ammessi](https://docs.z.ai/devpack/usage-policy), e RustDot non è
  nell'elenco.
- **Qwen Coding Plan** vale [solo nei programmi per scrivere codice](https://www.alibabacloud.com/help/en/model-studio/coding-plan),
  non per l'uso automatico.
- **Claude.ai:** Anthropic [non permette alle altre app](https://code.claude.com/docs/en/legal-and-compliance) di
  offrirne l'accesso. RustDot non lo fa e non vede le tue credenziali: avvia il programma che hai già.

Usare un piano fuori dalle sue regole può costarti l'account. La strada più sicura nel tempo è una chiave API.

### Meno token

I pulsanti «Guarda subito» leggono posta, agenda, commenti e file senza modello. Un'automazione può partire da quei
dati e chiamare il modello solo se c'è qualcosa di nuovo. Al modello arrivano solo gli strumenti che servono alla
richiesta. Il consumo è in Impostazioni → Modello.

## Strumenti

La pagina **Strumenti** ha tre parti: i servizi, le abilità e i permessi. I servizi sono schede con una ricerca. Le
credenziali sono tue: non c'è nessun server nostro in mezzo.

![La pagina Strumenti e un'automazione da approvare](docs/strumenti.png)

- **Google:** crei un'app nella tua console Google Cloud. Pubblicala, altrimenti l'accesso scade ogni 7 giorni.
- **Instagram:** serve un account professionale e un'app Meta. Serve anche l'accesso da fuori.
- **Gokapi:** indirizzo del tuo server e chiave API. Poi alleghi un file e chiedi «condividilo per tre giorni».
- **Figma:** un token personale. Figma non permette di creare livelli dall'esterno, quindi le schermate disegnate da
  RustDot entrano nei tuoi file con un piccolo plugin, incluso e spiegato nella pagina.
- **Pronti da aggiungere:** Exa, Firecrawl, Context7, DeepWiki, Microsoft Learn e AWS Knowledge senza account; GitHub
  e Stripe con un token.
- **Qualunque altro servizio** con un server MCP raggiungibile via HTTP, anche con un token.

In **Permessi** decidi che cosa può fare da solo. Spegni quello che non usi: i modelli piccoli lavorano meglio con
poche scelte.

## Abilità

Un'abilità spiega al modello come si fa bene un lavoro, passo per passo. Così anche un modello piccolo segue un metodo
già pronto. Ce ne sono 14 incluse:

- **posta e agenda:** riassumere la posta, rispondere a una mail, mettere in ordine la posta, preparare la giornata,
  fissare un appuntamento;
- **ricerca e testi:** ricerca approfondita, confrontare prima di comprare, riassumere un documento, scrivere un testo;
- **creare:** un bot o un'automazione, un post per Instagram, una schermata in Figma, un programma;
- **commenti:** rispondere ai commenti.

Entra da sola quando la richiesta contiene le sue parole, oppure la scegli con il pulsante a forma di libro quando
scrivi. Il messaggio mostra quale è stata usata. In Strumenti → Abilità puoi leggerle, cambiarle, spegnerle, crearne
di nuove e importare un file `SKILL.md`. Puoi anche dire in un incarico «salva questo metodo come abilità».

Un'abilità importata è testo che il modello seguirà: leggila prima di salvarla.

## Automazioni

Sono incarichi che partono da soli: una volta, ogni ora, ogni giorno, in certi giorni della settimana, ogni mese.

Scrivi nella pagina Automazioni che cosa deve succedere e quando, per esempio «ogni mattina alle 8 riassumi le email
non lette». L'assistente chiede quello che manca, prepara le istruzioni e ti mostra il modulo da confermare. Puoi
farlo anche da qualunque incarico. Con «Cambiala parlando» modifichi quelle che hai, e con «Prova ora» le fai partire
subito. Chi preferisce può compilare il modulo.

Se il computer è spento all'ora prevista, l'automazione parte una volta sola alla riaccensione.

## Voce

In Impostazioni → Voce installi una parte, l'altra o tutte e due. Lavorano sul computer di RustDot: la tua voce non va
a nessun servizio esterno e le registrazioni vengono cancellate subito.

- **Dettatura** (circa 460 MB): premi il microfono, parli fino a quattro minuti, poi «Trascrivi». Il testo arriva nel
  riquadro, dove lo correggi prima di inviare. Riconosce da solo 25 lingue europee, italiano compreso.
- **Lettura** (circa 120 MB): dieci voci in 31 lingue, con velocità regolabile. Sotto ogni risposta c'è «Ascolta».
  Puoi farle leggere da sole sempre, o solo quando hai dettato.

Dal telefono il microfono funziona solo con un indirizzo https: vedi sotto. I modelli sono
[Parakeet v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) di NVIDIA (licenza CC BY 4.0) e
[Supertonic 3](https://huggingface.co/Supertone/supertonic-3), e girano con
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx).

## Usarlo da fuori casa

In Impostazioni → Accesso scegli come avere un indirizzo fisso. Si fa una volta sola: RustDot lo riattiva a ogni
avvio, e da tutti i dispositivi entri con la stessa password.

- **Non hai un dominio:** con un account [Tailscale](https://tailscale.com/pricing) gratuito ottieni un indirizzo che
  finisce per `ts.net`, aperto a tutti i browser con [Funnel](https://tailscale.com/kb/1223/funnel). Su Linux RustDot
  usa una copia tutta sua, senza installare niente. Su macOS e Windows serve l'app di Tailscale. Gli altri dispositivi
  dello stesso account possono raggiungere anche i programmi attivi sul computer: usa un account solo tuo.
- **Hai un dominio su Cloudflare:** accedi, scegli il dominio e ottieni per esempio `rustdot.iltuodominio.it`. Per una
  protezione in più puoi attivare
  [Cloudflare Access](https://developers.cloudflare.com/cloudflare-one/policies/access/), lasciando libero il percorso
  `/media/*`, da cui Instagram scarica le foto.
- **Vuoi solo provare:** un indirizzo temporaneo non richiede account, ma cambia a ogni avvio.

Sul telefono scegli «Aggiungi a schermata Home» per usarlo come un'app.

**Se il computer va in sospensione** non riceve niente, e da internet nessuno può svegliarlo. Ci sono due rimedi:

- in Impostazioni → Sistema attiva «Non far dormire il computer»;
- tieni RustDot su un dispositivo piccolo sempre acceso, per esempio un Raspberry Pi, e indica lì come modello il
  server del computer grande. Con «Sveglialo quando serve» lo accende dalla rete (Wake-on-LAN) quando arriva una
  richiesta.

**Notifiche.** In Impostazioni → Notifiche le attivi su ogni dispositivo: arrivano quando una richiesta aspetta la tua
conferma, anche a RustDot chiuso. Serve un indirizzo https fisso e, su iPhone e iPad, l'app aggiunta alla schermata
Home. Gli avvisi passano dai servizi di Google, Apple o Mozilla, ma partono vuoti: il testo lo legge il dispositivo
dal tuo server.

## Personalizzarlo

Ogni modifica si vede subito su tutti i dispositivi:

- **Aspetto:** sette temi chiari e scuri, ogni singolo colore, carattere, dimensioni, angoli, spaziatura, immagine di
  sfondo, CSS personale. Se un colore rende illeggibile il testo, te lo dice.
- **Disposizione:** posizione del menu, quali voci e in che ordine, blocchi della pagina iniziale, scorciatoie alle
  richieste che fai spesso.
- **Assistente:** nome, carattere, istruzioni sempre valide, numero massimo di passaggi.

In Sistema puoi esportare il profilo e importarlo altrove. Se una modifica rende l'interfaccia inutilizzabile, apri
`/?base`: ignora le tue scelte finché non le correggi.

## Sicurezza

L'agente legge testi scritti da altri, che possono contenere istruzioni ostili. Per questo le difese stanno nel codice
e non nelle istruzioni al modello:

- Le azioni che scrivono chiedono conferma, e la descrizione dell'elemento viene letta dal servizio.
- Dopo aver letto dati privati, gli indirizzi web composti dal modello chiedono conferma.
- La lettura di pagine non può raggiungere la rete di casa.
- I token sono cifrati con una chiave tenuta in un file separato dal database.

«Non chiedere più» toglie la conferma a quell'azione in tutti gli incarichi: per le email è sconsigliato.

Se perdi un dispositivo, cambia la password in Impostazioni → Accesso: tutti gli altri vengono scollegati.

I dati stanno in una cartella sola, indicata in Impostazioni → Sistema. Per un backup completo copiala tutta: contiene
anche la chiave.

## Se qualcosa non va

**Password dimenticata.** Sul computer su cui gira RustDot:

```bash
# Linux
~/.local/share/rustdot/bin/rustdot reset-password
# macOS
~/Library/"Application Support"/RustDot/bin/rustdot reset-password
# Windows, in PowerShell
& "$env:LOCALAPPDATA\RustDot\bin\rustdot.exe" reset-password
```

**L'accesso con ChatGPT si ferma con un errore.** Riprova in una finestra privata del browser. Se continua, usa un
altro tipo di collegamento: non tutti gli account permettono questo accesso.

**«Questo llama.cpp è più vecchio del modello».** RustDot sta usando una copia che avevi già. In «Scarica un altro
modello» scegli llama.cpp e premi «Installa una copia aggiornata».

**Kimi Code chiede di accedere.** L'accesso scade: scrivi `kimi login` nel terminale.

**Il microfono non parte.** Il browser lo concede solo con https o sul computer di RustDot stesso.

**Manca spazio.** In Impostazioni → Modello, «Libera spazio» elimina i modelli scaricati.

## Che cosa è provato

RustDot è una **beta**. Per non farti scoprire i limiti da solo:

| | Stato |
| --- | --- |
| Incarichi con server llama.cpp e Ollama già accesi, Claude Code, server MCP pubblici, tunnel Cloudflare temporaneo | Provati davvero |
| Ricerca dei modelli, scaricamento da Hugging Face con interruzione e ripresa | Provati davvero |
| Interfaccia su computer e telefono, chiara e scura, anche a 320 px | Provata in Chromium |
| Creare un'automazione parlando | Provata dall'inizio alla fine con un modello simulato. Con un modello vero dipende da quanto è capace |
| llama.cpp installato e avviato da RustDot | L'avvio è provato, una conversazione intera no |
| Dettatura e lettura | Il percorso è provato con programmi simulati. Qualità e velocità in italiano non sono misurate |
| Google, Instagram, Gokapi, Figma, accesso con ChatGPT, indirizzi fissi, Wake-on-LAN | Solo con servizi simulati |
| Chiavi di Kimi, GLM, Qwen, DeepSeek e degli altri servizi | Gli indirizzi rispondono e rifiutano una chiave falsa. Nessuna chiave vera provata |
| Installazione di vLLM e AirLLM | Non provata |

Se provi una di queste parti, [racconta com'è andata](https://github.com/hexstudio-tech/RustDot/issues).

## Sviluppo

Servono [Rust](https://rustup.rs), Node 22.18 o successivo e un compilatore C. Su Linux `scripts/install.sh` compila e
avvia RustDot come servizio.

```bash
(cd web && npm install && npm run build)
cargo run                 # server su 127.0.0.1:7777
cd web && npm run dev     # interfaccia con ricaricamento automatico
cargo test                # usa servizi simulati, non serve un modello
(cd web && npm test)      # calcoli dell'interfaccia
```

Scelte, struttura e cose ancora da fare sono nel [piano](docs/PIANO.md).

## Licenza

[MIT](LICENSE)

RustDot è un progetto indipendente, scritto in Rust. Non è legato al progetto Rust né alla Rust Foundation.
