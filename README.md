<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" alt="">
</p>

<h1 align="center">KONdata cleaner</h1>

<p align="center">
  <b>Your files are gossiping about you. This makes them shut up.</b>
</p>

<p align="center">
  <a href="../../releases/latest"><img src="https://img.shields.io/github/v/release/Alfyus/kondata-cleaner?style=flat-square&color=ffe45c&labelColor=1f242b" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux-1f242b?style=flat-square" alt="Windows, macOS, Linux">
  <img src="https://img.shields.io/badge/size-~5%20MB-1f242b?style=flat-square" alt="About 5 MB">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-1f242b?style=flat-square" alt="GPL-3.0"></a>
</p>

<p align="center">
  🇬🇧 English · <a href="README.it.md">🇮🇹 Leggi in italiano</a>
</p>

<p align="center">
  <img src="docs/screenshot.png" width="780" alt="KONdata cleaner showing the GPS position, phone model and author name found inside a photo">
</p>

---

## The problem

You send a photo of your new desk. The photo also sends:

- the exact spot where you were standing, to five decimal places
- the phone you own, and sometimes its serial number
- the date and time down to the second
- the app you edited it with

Office documents are worse. That "anonymous" Word file knows who wrote it, who touched it last, which company the license is registered to and how many minutes you spent on it. Export it to PDF and the pictures inside keep their own GPS data on top of all that.

None of this is visible when you open the file. That's the point of metadata, and also the problem.

## The fix

1. **Drop** files or whole folders on the window.
2. **Look** at what's hidden in them. The worrying stuff is highlighted in yellow.
3. **Clean.** Every value gets blacked out, and you get a copy with nothing left inside.

Pixels, audio and video are **never re-encoded**. The clean file looks and sounds exactly like the original, because it is the original minus the gossip.

Everything happens on your computer. There's no upload, no account and no telemetry. It doesn't even connect to the internet.

## What it cleans

| | Files | What goes away |
| :-: | --- | --- |
| 🖼️ | JPEG, PNG, WebP | EXIF (GPS, camera, serial numbers, dates, software), XMP, IPTC, comments, thumbnails, PNG text such as AI image prompts |
| 🎬 | MP4, MOV, M4A, 3GP | Location, phone make and model, recording date, titles, Apple and Android tags, XMP, encoder name |
| 🎵 | MP3 | ID3v1, ID3v2 and APE tags, cover art included |
| 📄 | PDF | Author, title, creator app, dates, XMP, document ID, editor leftovers, **and the EXIF of every photo inside** |
| 📝 | DOCX, XLSX, PPTX | Author, last editor, company, editing time, template, custom properties, names on comments and tracked changes, **EXIF of pasted photos** |
| 📊 | ODT, ODS, ODP | All of the above, plus the printer name LibreOffice likes to remember |

Two things are kept on purpose. Photo **orientation** stays, otherwise your sideways shots would come out rotated. **Colour profiles** stay too, so colours don't shift.

## What it won't save you from

Some honesty, because a privacy tool that oversells itself is a liability:

- **What you can see stays.** A face, a street sign or a name in the text is content, not metadata.
- **Telemetry tracks stay.** GoPro, Insta360 and many dashcams record GPS as a data stream inside the video. You get a warning when the app finds one, but removing it means rebuilding the file.
- **Not supported yet:** HEIC, AVIF, MKV, FLAC, RAW. Pull requests are very welcome.
- **File names and dates on disk** aren't inside the file. If `holiday_at_marcos_house.jpg` gives too much away, rename it.
- **Password-protected PDFs** are left alone.

Doing something where a mistake really matters, like leaking documents? Also check the output with [mat2](https://0xacab.org/jvoisin/mat2) or [ExifTool](https://exiftool.org). Two tools are better than one.

## Get it

Download the right installer for your system from the **[latest release](../../releases/latest)**:

| System | File |
| --- | --- |
| Windows | `.msi` or `-setup.exe` |
| macOS (Intel and Apple Silicon) | `.dmg` |
| Linux | `.AppImage`, `.deb` or `.rpm` |

> **macOS:** the app isn't notarized yet, so the first time macOS will refuse to open it. Go to System Settings, Privacy & Security, and press **Open Anyway**.

You can also pass files when you launch it, which makes "Open with" work from any file manager:

```sh
kondata-cleaner holiday.jpg contract.pdf
```

## Build it yourself

You need [Rust](https://rustup.rs) and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system. On Linux that's `libwebkit2gtk-4.1-dev`. Windows 10 and 11 already ship WebView2.

```sh
cargo install tauri-cli --version "^2" --locked
cargo tauri dev        # run it
cargo tauri build      # installers end up in target/release/bundle
```

All the cleaning happens in `core/`, a plain Rust library with no GUI attached. It comes with tests and a tiny CLI for poking at files:

```sh
cargo test -p kondata-core
cargo run -p kondata-core --example kondata -- photo.jpg           # inspect
cargo run -p kondata-core --example kondata -- --clean photo.jpg   # clean
```

The sample files in `core/tests/fixtures` come from `scripts/make_fixtures.py`. They're stuffed with fake but realistic metadata. Mario Rossi doesn't exist, don't look for him.

## How it works

<details>
<summary><b>Under the hood</b> (click to expand)</summary>

<br>

Everything happens at the container level. Compressed data is never decoded.

- **Images:** metadata segments and chunks are dropped, and the image data is copied as it is. Multi-picture JPEGs, like HDR gain maps and depth maps, get their internal index rewritten so nothing breaks.
- **MP4/MOV:** metadata boxes are renamed to `free` and zeroed instead of cut out. Every offset in the file stays valid, so a 10 GB video costs one file copy and a few tiny writes.
- **Office and OpenDocument:** the zip is rewritten with the property files emptied, people's names blanked, embedded photos cleaned and every timestamp set to the same fixed date.
- **PDF:** rewritten without the info dictionary and metadata streams, embedded JPEGs cleaned, then pruned of anything no longer referenced.

The result is written next to the original first and moved into place only when it's complete. If the app crashes halfway, you don't end up with half a file.

The interface is plain HTML, CSS and JavaScript on [Tauri](https://tauri.app), running on the WebView your system already has. No Electron and no bundled Chromium, which is how the whole app stays around 5 MB.

</details>

## Contributing

Found a file that didn't come out clean? That's the most useful bug report there is. Open an issue, but **please don't attach anything private**: make a sample that shows the same problem.

Adding a format? Bring a fixture in `scripts/make_fixtures.py` and a round-trip test in `core/tests/roundtrip.rs`, and you'll make the maintainer very happy.

## License

[GPL-3.0-or-later](LICENSE): free as in freedom, and it stays that way. The bundled Public Sans font is under the [SIL Open Font License](ui/fonts/OFL.txt).

<p align="center"><sub>Made by <a href="https://github.com/Alfyus">Alfyus</a> with the Kon Community 🖤💛</sub></p>
