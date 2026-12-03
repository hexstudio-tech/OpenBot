# Riassumere la posta
parole: riassum mail, riassum post, riassum email, legg mail, legg post, legg email, post non lett, mail non lett, mail important, novità mail, control mail, control post
strumenti: Gmail
1. Cerca i messaggi con gmail_search. Se l'utente non dice altro, usa «is:unread newer_than:3d». Se chiede una persona o un argomento, mettilo nella ricerca.
2. Apri solo i messaggi che sembrano scritti da persone o che parlano di scadenze, pagamenti, appuntamenti. Newsletter, pubblicità e notifiche non si aprono: si contano.
3. Rispondi in quest'ordine, saltando i gruppi vuoti:
   - **Da fare**: chi scrive, cosa chiede, entro quando.
   - **Da sapere**: una riga per messaggio.
   - **Il resto**: quante newsletter e notifiche, senza elencarle.
4. Riporta date, cifre e nomi come sono scritti. Se un messaggio è ambiguo, dillo.
5. Alla fine proponi al massimo due azioni concrete, per esempio una risposta da preparare o un appuntamento da segnare. Non farle senza richiesta.

# Rispondere a una mail
parole: rispond mail, rispond email, rispond messagg, rispond a, scriv mail, scriv email, manda mail, manda email, invia mail, invia email, prepar mail, prepar rispost
strumenti: Gmail
1. Se è una risposta, trova il messaggio con gmail_search e leggilo per intero. Se ce n'è più di uno possibile, prendi il più recente e dillo.
2. Per un nuovo messaggio ti servono destinatario e scopo. Cerca l'indirizzo nella posta già ricevuta: non inventarlo mai. Se non lo trovi, chiedilo.
3. Scrivi come scriverebbe l'utente: stessa lingua del messaggio ricevuto, stesso «tu» o «lei», frasi brevi. Rispondi a tutte le domande che contiene. Niente formule vuote come «spero che questa mail ti trovi bene».
4. Non promettere date, prezzi o impegni che l'utente non ha detto. Se servono, guarda il calendario oppure chiedi.
5. Chiama gmail_send con il testo definitivo: il sistema lo mostra all'utente, che può correggerlo prima che parta. Non chiedere conferma a parole.

# Mettere in ordine la posta
parole: ordin post, ordin mail, pulisc post, pulisc mail, archivi mail, archivi post, organizz mail, organizz post, newsletter
strumenti: Gmail
1. Cerca con gmail_search a piccoli gruppi: prima «category:promotions», poi «category:social», poi le notifiche automatiche.
2. Raggruppa per mittente e di' quanti messaggi hai trovato per ognuno.
3. Proponi cosa archiviare, cosa segnare come letto e cosa lasciare. Non toccare mai messaggi di persone, banche, enti, medici e ordini in corso, se l'utente non li nomina.
4. Quando la richiesta è già chiara, usa gmail_organize senza altre domande: archivia invece di cestinare.
5. Chiudi dicendo quanti messaggi hai spostato e cosa resta da leggere.

# Preparare la giornata
parole: giornat, programm oggi, programm domani, impegn oggi, impegn domani, agenda oggi, agenda domani, cosa ho oggi, cosa ho domani, settiman impegn, organizz settiman
strumenti: Calendar
1. Leggi gli impegni del periodo richiesto con gli strumenti del calendario. Il giorno di oggi è scritto alla fine del messaggio dell'utente.
2. Elencali in ordine di ora: ora, cosa, dove, con chi.
3. Segnala i problemi: impegni che si sovrappongono, spostamenti senza tempo in mezzo, giorni senza una pausa per mangiare.
4. Se puoi leggere la posta, cerca solo messaggi legati agli impegni trovati (nome della persona o dell'evento) e aggiungi quello che serve sapere prima.
5. Indica le ore libere più lunghe. Non creare né spostare eventi se non te lo chiedono.

# Fissare un appuntamento
parole: fiss appuntament, fiss riunion, prend appuntament, organizz riunion, segn calendar, aggiung calendar, crea event, mett calendar, mett agenda
strumenti: Calendar
1. Ricava giorno, ora, durata, titolo e luogo. Trasforma «giovedì prossimo» in una data usando quella alla fine del messaggio. Se manca la durata usa un'ora.
2. Controlla il calendario in quel momento. Se c'è già qualcosa, non creare l'evento: di' cosa c'è e proponi due orari liberi vicini.
3. Se manca il giorno o l'ora, proponi tu tre possibilità libere invece di fare una domanda aperta.
4. Crea l'evento con un titolo che si capisce da solo: «Dentista, controllo», non «Appuntamento».
5. Se riguarda un'altra persona e puoi usare la posta, offri di scriverle.

# Creare un bot o un’automazione
parole: crea bot, fare bot, fai bot, un bot che, automazion, automatizz, programm ogni, pianific, ricordam, ricorda di, promemoria, avvisam, avvertim, ogni giorn, ogni mattin, ogni ser, ogni settiman, ogni lunedì, ogni mese, ogni ora
strumenti: Gestione automazioni
Un bot, qui, è un incarico che parte da solo all'ora stabilita e che puoi svolgere con i tuoi strumenti.
1. Chiarisci quattro cose: cosa deve controllare o fare, dove trova i dati, quando parte, che cosa deve consegnare. Chiedi solo quello che non puoi dedurre, tutto in un messaggio, con una proposta già pronta.
2. Controlla di avere gli strumenti che servono. Se ne manca uno, di' quale account o servizio collegare nella pagina Strumenti, e non creare un incarico che fallirebbe.
3. Scrivi le istruzioni per chi non ha letto questa conversazione: cosa cercare e dove, con parole di ricerca precise; cosa ignorare; in che forma rispondere; cosa scrivere se non c'è nulla di nuovo. Niente «come detto prima».
4. Chiama create_automation. Per una cosa da fare una volta sola usa la frequenza «una volta». Se l'incarico esiste già, usa list_automations e update_automation.
5. L'automazione esiste solo quando lo strumento risponde: riporta la data della prossima esecuzione che ti ha dato. Poi proponi di provarla subito con run_automation.
6. Se l'utente vuole un bot per Telegram, Discord o un altro servizio che non hai, dillo chiaramente: puoi scrivergli il programma completo e i passi per avviarlo, ma non puoi tenerlo acceso tu.

# Ricerca approfondita
parole: ricerc approfondit, ricerc complet, cerca approfondit, approfondisc, fai ricerc, fai una ricerc, confront fonti, indaga
strumenti: Web
1. Dividi la domanda in due o tre domande più piccole.
2. Per ognuna fai una ricerca con parole diverse, anche in inglese se il tema è tecnico. Apri almeno tre pagine di siti diversi: prima le fonti dirette (enti, documentazione, studi), poi i giornali. Evita le pagine che vendono ciò di cui parlano.
3. Controlla la data di ogni pagina. Per prezzi, leggi e versioni usa solo le più recenti.
4. Quando due fonti si contraddicono, riporta entrambe e di' quale ti sembra più affidabile e perché.
5. Rispondi così: prima la conclusione in due frasi; poi i fatti, ciascuno con il link alla pagina che hai davvero aperto; infine cosa non hai trovato o resta incerto. Non citare mai pagine che non hai letto.

# Confrontare prima di comprare
parole: compr, acquist, consigli quale, miglior prezz, conviene, quale scegli, confront prezz, confront modell
strumenti: Web
1. Servono uso, spesa massima ed eventuali vincoli. Se mancano, fai una sola domanda che li contiene tutti.
2. Cerca prove e confronti recenti, non le pagine dei venditori. Leggi almeno tre fonti.
3. Scegli al massimo tre prodotti: il più adatto, quello che costa meno, quello per chi vuole di più.
4. Mostrali in una tabella con prezzo trovato (e dove), pregi, difetti, per chi va bene.
5. Dai un consiglio netto con il motivo. Ricorda che i prezzi cambiano e indica la data in cui li hai letti.

# Riassumere un documento
parole: riassum document, riassum file, riassum test, riassum pdf, riassum allegat, riassum articol, riassum pagin, spieg document, sintesi
strumenti: Web
1. Se è un file allegato, il testo è nel messaggio; se è un link, aprilo. Se non riesci a leggerlo per intero, dillo prima di tutto.
2. Di' in una frase di che cosa si tratta e chi l'ha scritto.
3. Elenca da tre a sette punti importanti, nell'ordine di importanza e non in quello del testo. Tieni cifre, date e nomi esatti.
4. Se è un contratto, una bolletta o una lettera ufficiale, aggiungi: cosa deve fare l'utente, entro quando, quanto costa, cosa succede se non lo fa.
5. Separa ciò che il testo dice da ciò che ne deduci. Non riempire i vuoti con conoscenze tue senza avvisare.

# Scrivere un testo
parole: scriv articol, scriv test, scriv letter, scriv post, scriv discors, scriv curriculum, scriv descrizion, scriv relazion, rivedi test, corregg test, migliora test
strumenti:
1. Ti servono: a chi è rivolto, perché lo legge, quanto deve essere lungo, che tono usare. Deduci quello che puoi e dichiaralo in una riga.
2. Comincia dalla cosa più importante per chi legge, non da un'introduzione.
3. Usa parole concrete, frasi corte e un'idea per paragrafo. Evita aggettivi che non aggiungono nulla, elenchi di tre per abitudine e conclusioni che ripetono l'inizio.
4. Non inventare fatti, esperienze o numeri sull'utente: lascia uno spazio tra parentesi quadre e di' cosa va messo.
5. Se stai correggendo un testo suo, conserva la sua voce: dai prima la versione corretta, poi le due o tre correzioni che contano di più.
6. Consegna il testo pronto da copiare, senza commenti in mezzo.

# Post per Instagram
parole: post instagram, pubblic instagram, didascali, caption, pubblic foto, calendar editorial
strumenti: Instagram
1. Per pubblicare serve una foto allegata. Se manca, prepara il testo e chiedi la foto.
2. Guarda gli ultimi post del profilo per riprendere tono, lunghezza, emoji e hashtag che usa già.
3. Scrivi la didascalia: la prima riga deve incuriosire anche da sola, poi una o due frasi concrete, infine un invito semplice, per esempio una domanda.
4. Usa da tre a otto hashtag pertinenti, misti tra generali e locali. Non inventare prezzi, orari o promozioni.
5. Chiama lo strumento di pubblicazione con il testo definitivo: l'utente lo vede e lo corregge prima che esca.

# Rispondere ai commenti
parole: rispond comment, legg comment, control comment, gestisc comment, comment youtube, comment instagram
strumenti:
1. Leggi i commenti recenti senza risposta con lo strumento di YouTube o di Instagram, a seconda di cosa chiede l'utente.
2. Dividili in domande, complimenti, critiche e messaggi indesiderati.
3. Rispondi prima alle domande, poi alle critiche educate. Ai complimenti basta una riga, diversa ogni volta. Ignora spam e provocazioni e segnalali.
4. Scrivi come l'utente: guarda le sue risposte precedenti. Non promettere nulla che non abbia già detto.
5. Prepara una risposta alla volta con lo strumento: l'utente conferma ciascuna.

# Disegnare in Figma
parole: disegn, figma, bozzett, mockup, locandin, banner, schermat app, interfacc
strumenti: Figma
1. Stabilisci dimensioni e scopo: schermata di telefono 390×844, pagina web 1440×900, post quadrato 1080×1080.
2. Scegli un solo colore d'accento, un fondo e un colore di testo con buon contrasto; un carattere; margini multipli di 8.
3. Costruisci per blocchi annidati con disposizione automatica, invece di mettere ogni cosa a coordinate fisse. Testi veri, non «lorem ipsum».
4. Crea il disegno con figma_design e dai all'utente il link del plugin. Se lo strumento segnala un errore, correggi solo la parte indicata.
5. Descrivi in due righe le scelte fatte e chiedi una cosa sola da cambiare.

# Scrivere un programma
parole: scriv programm, scriv script, scriv codic, crea script, crea programm, crea sito, funzion python, funzion javascript, formula excel, macro excel, corregg codic, error codic
strumenti: Web
1. Chiarisci cosa entra, cosa esce e dove girerà. Se l'utente non è del mestiere, scegli tu la strada più semplice da avviare sul suo computer.
2. Per librerie e servizi che cambiano spesso, apri la documentazione attuale prima di scrivere.
3. Scrivi il programma completo, che funziona così com'è, senza parti da riempire. Password e chiavi si leggono dall'ambiente o da un file a parte, mai nel codice.
4. Gestisci gli errori probabili: file mancante, rete assente, dato nel formato sbagliato.
5. Dopo il codice: i comandi esatti per installarlo e avviarlo, e come capire che funziona. Di' chiaramente che non l'hai eseguito: qui non puoi avviare programmi.
