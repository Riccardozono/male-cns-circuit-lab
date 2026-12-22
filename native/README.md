# MAL-E CNS Circuit Lab per Windows nativo

Build di sviluppo della 5.7.1 per Windows x64. Il portable gira offline senza Electron, WebView2, Node o server locale. La finestra, l’interfaccia Bevy, i solutori neurali V2–V5, la geometria della pista, la fisica, il calcolo delle ricompense, la classifica degli agenti, l’ottimizzatore diagonale, il generatore casuale, il cronometraggio del confronto e la gestione dei salvataggi usano Rust. Rust scandisce i passi fisici a 60 Hz, aggiorna i comandi e registra la conclusione delle prove prima del cambio di generazione. QuickJS resta incorporato per lo stato degli agenti, le funzioni di collegamento, la composizione del punteggio, la riproduzione e il ricambio delle generazioni e il supporto a date storiche dei salvataggi.

## Motore Rust

La libreria `native/core` esegue geometria, altimetria, 11 sensori visivi, 17 ingressi fisici, dinamica della Porsche, ricompense, generazione pseudocasuale e propagazione neurale densa e sparsa. Il modulo Rust `learning` codifica i sensori e traduce le attività neurali in sterzo, gas e freno. Calcola le variazioni speculari dei pesi, l'ampiezza dell'esplorazione e l'aggiornamento della distribuzione. Per V3 il core Rust conserva i contesti neurali in movimento e decide quando acquisire uno stato di pratica. Il cambio manuale e quello automatico trasferiscono questi contesti ai genitori prima della riproduzione. La selezione delle famiglie e il passaggio fra generazioni richiedono ancora lo stato condiviso con QuickJS. Il core si compila autonomamente con Serde. Per verificare la libreria dalla radice del progetto:

```powershell
cargo test --manifest-path native/Cargo.toml -p circuit-core --locked
cargo tree --manifest-path native/Cargo.toml -p circuit-core --locked
```

La build desktop dipende ancora da `rquickjs`. Le prove della libreria da sola non verificano il passaggio fra generazioni, la compatibilità dei salvataggi o la grafica.

## Guida

Aprire `MAL-E-CNS-Circuit-Lab-native-x64.exe`. Al primo avvio la sessione parte con 16 auto V5 nel Laboratorio, in panoramica. Le impostazioni permettono di selezionare circuito, modello, camera, popolazione e mutazione. Il controllo della velocità imposta un obiettivo tra 0,5× e 30×. Il pannello mostra separatamente la velocità effettiva.

- **Sessione** mostra circuito, telemetria, storico delle generazioni e comandi di salvataggio. Le diagnostiche separano i test di propulsione dall’apprendimento. Sono disponibili cambio sequenziale, ABS e TC. Spazio mette in pausa o riprende, C cambia camera, Tab cambia auto e R mostra i raggi. Alt apre la barra dei menu e F11 attiva lo schermo intero.
- **Mappa 2D** usa una proiezione ortografica. In **Vista 3D** sono disponibili panoramica, inseguimento e prima persona con volante animato. Usare la rotella per lo zoom e trascinare con il pulsante destro in mappa, panoramica e prima persona.
- **Cervello 3D** visualizza le coordinate somatiche MaleCNS campionate. Si può scegliere vista e filtro, colorare per classe o attività, congelare l’attività e inquadrare un neurone tramite Body ID.
- **Affiancati** mostra circuito e cervello insieme.
- **Confronto modelli** prova V2–V5 in sequenza da zero con circuito, popolazione, mutazione e seed condivisi. Registra giri, generazioni finite e tempi, attende la fine naturale della generazione ed esporta il risultato in JSON. Il campo dei minuti accetta interi da 0 a 1440. Impostarlo a zero disattiva il limite. Da qui si possono anche importare, provare e affinare decoder V3 compatibili.

I tre profili di allenamento V3 della 5.7.1 si aprono già in pausa a Monza con 16 auto e un worker. Per sceglierli, avviare l’eseguibile con una delle opzioni seguenti.

- `--male-cns-training-copy-v3` apre Wide Readout con 128 neuroni di lettura.
- `--male-cns-training-copy-v3-baseline` apre Baseline con sensori centrolinea e 64 neuroni di lettura.
- `--male-cns-training-copy-v3-current` apre Current con sensori d’ingombro e 64 neuroni di lettura.

Per riprendere direttamente da un file, aggiungere `--training-copy-progress="C:\percorso\sessione.malecns-save"`. Usare un salvataggio V3 della 5.7.1 creato con il profilo selezionato. Il confronto V2–V5 continua a usare i profili standard anche da una sessione di allenamento.

Monza, Monaco, Le Mans e il laboratorio riusano i dati geometrici 5.7.1. Il renderer nativo usa altimetria, vie di fuga, cordoli, barriere, tribune, edifici, alberi e acqua preparati dagli asset esistenti. [Crediti auto](../outputs/assets/PORSCHE-3D-CREDITS.md) · [Crediti ambiente](../outputs/assets/ENVIRONMENT-CREDITS.md) · [Font](../outputs/assets/fonts/PROVENANCE.md).

Il solutore neurale V4/V5 usa la GPU quando disponibile e passa a CPU in caso di errore. Il formato 5.7.1 supporta i progressi multiworker con campione globale. Il ripristino valida versione, checksum, modello e stati dei worker e riparte in pausa all’inizio della generazione salvata.

La build Bevy usa uno shader nativo per il terreno e l’acqua e riprende cielo e nebbia della 5.7.1. La verifica della parità visiva resta aperta. QuickJS esegue ancora parti del runtime.

## Compilazione e verifica

Servono un toolchain Rust per Windows x64, un compilatore C per compilare QuickJS e Node per preparare le mesh dai sorgenti 5.7.1.

```powershell
cargo build --locked --manifest-path native/Cargo.toml
node native/verify-parity.cjs native/target/debug/male-cns-native.exe
node native/verify-parity.cjs native/target/debug/male-cns-native.exe --evolution
node native/verify-parity.cjs native/target/debug/male-cns-native.exe --practice
cargo test --locked --manifest-path native/Cargo.toml --no-default-features
node native/verify-runtime.cjs native/target/debug/male-cns-native.exe
native/target/debug/male-cns-native.exe --smoke .impeccable/review/native-smoke
```

I test deterministici confrontano posizioni, velocità, comandi neurali, punteggio, progressione e salvataggi. La modalità `--evolution` controlla anche gli aggiornamenti dell’ottimizzatore e i genomi dopo il cambio di generazione. La verifica `--practice` confronta V3 su Monza e Laboratorio con almeno 5.400 passi consecutivi per pista e tre generazioni concluse entro 24.000 passi. La verifica runtime copre il ripristino multiworker, la GPU e il fallback a CPU. La prova Windows controlla l’avvio, il movimento a Monza, la lettura dell’atlante, l’isolamento del confronto e il cambio di camera.
