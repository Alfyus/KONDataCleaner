<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" alt="">
</p>

<h1 align="center">KONdata cleaner</h1>

<p align="center">
  <b>I tuoi file parlano. Questa app li fa stare zitti.</b>
</p>

<p align="center">
  <a href="../../releases/latest"><img src="https://img.shields.io/github/v/release/Alfyus/kondata-cleaner?style=flat-square&color=ffe45c&labelColor=1f242b" alt="Ultima versione"></a>
  <img src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux-1f242b?style=flat-square" alt="Windows, macOS, Linux">
  <img src="https://img.shields.io/badge/peso-~5%20MB-1f242b?style=flat-square" alt="Circa 5 MB">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licenza-GPL--3.0-1f242b?style=flat-square" alt="GPL-3.0"></a>
</p>

<p align="center">
  <a href="README.md">🇬🇧 Read in English</a> · 🇮🇹 Italiano
</p>

<p align="center">
  <img src="docs/screenshot.png" width="780" alt="KONdata cleaner mostra la posizione GPS, il modello del telefono e il nome dell'autore trovati dentro una foto">
</p>

---

## Il problema

Mandi la foto della tua nuova scrivania. Insieme alla foto parte anche:

- il punto esatto in cui eri, con cinque cifre decimali
- il telefono che hai, e a volte il suo numero di serie
- data e ora al secondo
- l'app con cui l'hai modificata

Con i documenti va anche peggio. Quel file Word "anonimo" sa chi l'ha scritto, chi l'ha toccato per ultimo, a quale azienda è intestata la licenza e quanti minuti ci hai passato sopra. Lo esporti in PDF e le foto dentro si tengono anche il loro GPS.

Aprendo il file non vedi niente di tutto questo. È lo scopo dei metadati, ed è proprio questo il problema.

## La soluzione

1. **Trascina** file o cartelle intere nella finestra.
2. **Guarda** cosa nascondono. Le cose preoccupanti sono evidenziate in giallo.
3. **Pulisci.** Ogni valore viene oscurato e ottieni una copia in cui non resta più niente.

Pixel, audio e video **non vengono mai ricodificati**. Il file pulito si vede e si sente esattamente come l'originale, perché è l'originale, solo senza pettegolezzi.

Tutto succede sul tuo computer. Niente upload, niente account, niente telemetria. L'app non si collega nemmeno a internet.

## Cosa pulisce

| | File | Cosa sparisce |
| :-: | --- | --- |
| 🖼️ | JPEG, PNG, WebP | EXIF (GPS, fotocamera, numeri di serie, date, software), XMP, IPTC, commenti, miniature, testi PNG come i prompt delle immagini AI |
| 🎬 | MP4, MOV, M4A, 3GP | Posizione, marca e modello del telefono, data di registrazione, titoli, tag Apple e Android, XMP, nome dell'encoder |
| 🎵 | MP3 | Tag ID3v1, ID3v2 e APE, copertina compresa |
| 📄 | PDF | Autore, titolo, app di origine, date, XMP, ID del documento, avanzi degli editor, **e l'EXIF di ogni foto contenuta** |
| 📝 | DOCX, XLSX, PPTX | Autore, ultimo a modificarlo, azienda, tempo di modifica, modello, proprietà personalizzate, nomi su commenti e revisioni, **EXIF delle foto incollate** |
| 📊 | ODT, ODS, ODP | Tutto quello sopra, più il nome della stampante che LibreOffice ama ricordarsi |

Due cose restano di proposito. L'**orientamento** delle foto, altrimenti quelle scattate in verticale uscirebbero ruotate. E i **profili colore**, così i colori non cambiano.

## Da cosa non ti salva

Un po' di onestà, perché uno strumento per la privacy che promette troppo è un pericolo:

- **Quello che si vede resta.** Una faccia, un cartello stradale o un nome nel testo sono contenuto, non metadati.
- **Le tracce di telemetria restano.** GoPro, Insta360 e molte dashcam registrano il GPS come flusso di dati dentro il video. L'app ti avvisa quando ne trova una, ma toglierla vorrebbe dire ricostruire il file.
- **Non ancora supportati:** HEIC, AVIF, MKV, FLAC, RAW. Le pull request sono benvenutissime.
- **Nome del file e date sul disco** non stanno dentro il file. Se `vacanza_a_casa_di_marco.jpg` dice troppo, rinominalo.
- **I PDF protetti da password** non vengono toccati.

Se stai facendo qualcosa in cui un errore costa caro, tipo far uscire dei documenti, ricontrolla il risultato con [mat2](https://0xacab.org/jvoisin/mat2) o [ExifTool](https://exiftool.org). Due strumenti sono meglio di uno.

## Scaricala

Prendi l'installer giusto per il tuo sistema dall'**[ultima release](../../releases/latest)**:

| Sistema | File |
| --- | --- |
| Windows | `.msi` o `-setup.exe` |
| macOS (Intel e Apple Silicon) | `.dmg` |
| Linux | `.AppImage`, `.deb` o `.rpm` |

> **macOS:** l'app non è ancora notarizzata, quindi la prima volta macOS si rifiuterà di aprirla. Vai in Impostazioni di Sistema, Privacy e sicurezza, e premi **Apri comunque**.

Puoi anche passarle dei file all'avvio. Così funziona "Apri con" da qualsiasi file manager:

```sh
kondata-cleaner vacanza.jpg contratto.pdf
```

## Compilala da te

Ti servono [Rust](https://rustup.rs) e i [prerequisiti di Tauri](https://v2.tauri.app/start/prerequisites/) per il tuo sistema. Su Linux è `libwebkit2gtk-4.1-dev`. Windows 10 e 11 hanno già WebView2.

```sh
cargo install tauri-cli --version "^2" --locked
cargo tauri dev        # avviala
cargo tauri build      # gli installer finiscono in target/release/bundle
```

Tutta la pulizia avviene in `core/`, una libreria Rust normale senza interfaccia grafica. Ha i suoi test e una piccola CLI per curiosare nei file:

```sh
cargo test -p kondata-core
cargo run -p kondata-core --example kondata -- foto.jpg           # analizza
cargo run -p kondata-core --example kondata -- --clean foto.jpg   # pulisci
```

I file di esempio in `core/tests/fixtures` li genera `scripts/make_fixtures.py`. Sono pieni di metadati finti ma realistici. Mario Rossi non esiste, non cercarlo.

## Come funziona

<details>
<summary><b>Sotto il cofano</b> (clicca per aprire)</summary>

<br>

Tutto avviene a livello di contenitore. I dati compressi non vengono mai decodificati.

- **Immagini:** i segmenti e i chunk dei metadati vengono eliminati, i dati dell'immagine copiati così come sono. Nei JPEG con più immagini, come le mappe HDR e di profondità, l'indice interno viene aggiornato per non rompere niente.
- **MP4/MOV:** i box dei metadati vengono rinominati in `free` e azzerati invece di essere tagliati. Tutti gli offset del file restano validi, quindi un video da 10 GB costa una copia del file e qualche scrittura minuscola.
- **Office e OpenDocument:** lo zip viene riscritto con i file delle proprietà svuotati, i nomi delle persone cancellati, le foto incorporate pulite e tutte le date impostate allo stesso valore fisso.
- **PDF:** riscritto senza il dizionario delle informazioni e senza i flussi di metadati. I JPEG incorporati vengono puliti, poi si elimina tutto quello che non è più referenziato.

Il risultato viene scritto prima accanto all'originale e spostato al suo posto solo quando è completo. Se l'app si chiude a metà, non ti ritrovi con mezzo file.

L'interfaccia è HTML, CSS e JavaScript puri su [Tauri](https://tauri.app), e gira sul WebView che il tuo sistema ha già. Niente Electron e niente Chromium incluso: è così che l'app resta sui 5 MB.

</details>

## Contribuire

Hai trovato un file che non è uscito pulito? È la segnalazione più utile che ci sia. Apri una issue, ma **per favore non allegare niente di privato**: crea un file di esempio che mostri lo stesso problema.

Vuoi aggiungere un formato? Porta un file di esempio in `scripts/make_fixtures.py` e un test in `core/tests/roundtrip.rs`, e renderai il maintainer molto felice.

## Licenza

[GPL-3.0-or-later](LICENSE): libera nel senso di libertà, e resta così. Il font Public Sans incluso è sotto [SIL Open Font License](ui/fonts/OFL.txt).

<p align="center"><sub>Fatto da <a href="https://github.com/Alfyus">Alfyus</a> con la Kon Community 🖤💛</sub></p>
