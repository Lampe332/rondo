<p align="center">
  <img src="docs/images/readme/banner-deda07bb.webp" alt="Rondo: roleplay with AI characters on your own PC." width="100%">
</p>

<p align="center">
  Chat with characters while the model runs on your own graphics card.<br>
  No account, no subscription. A Windows app, with a phone remote over Wi-Fi.
</p>

<p align="center">
  <a href="https://github.com/Lampe332/lorelamp/releases"><img src="https://img.shields.io/badge/download-0.2.0%20beta-9fdcc0?style=flat-square&labelColor=0e372e" alt="Download the latest release"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-9fdcc0?style=flat-square&labelColor=0e372e" alt="Windows 10 or 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-9fdcc0?style=flat-square&labelColor=0e372e" alt="License: AGPL-3.0"></a>
</p>

<p align="center">
  <a href="#download">Download</a> &nbsp;·&nbsp;
  <a href="#quick-start">Quick start</a> &nbsp;·&nbsp;
  <a href="#phone-and-tablet">Phone</a> &nbsp;·&nbsp;
  <a href="#privacy">Privacy</a> &nbsp;·&nbsp;
  <a href="CHANGELOG.md">Changelog</a>
</p>

Rondo is a roleplay chat app for Windows. Bring your character cards or build new ones. Rondo sets up [llama.cpp](https://github.com/ggml-org/llama.cpp), suggests a model your graphics card can handle, and keeps every story on your own disk.

It's a beta, made by one person.

<p align="center">
  <img src="docs/images/readme/desktop-94a26756.webp" alt="Two desktop screens. Left: the home screen with the last story up front and six character portraits below. Right: a chat with a botanist on a space station in messenger layout, her portrait large beside the chat." width="100%">
</p>

<p align="center">
  <img src="docs/images/readme/devices-66e335f9.webp" alt="Rondo on a tablet, with the character and her chats beside the story, and on two phones: the same chat, and the character library with search and stars." width="100%">
</p>

<p align="center"><sub>The characters are made up for these pictures. A small model on a CPU wrote every reply.</sub></p>

## What you can do

- **Chat.** Regenerate, continue, edit, rewind (with undo) or branch off. Pick a book, bubble, messenger or dense layout, and one of 16 backgrounds or your own.
- **Import characters.** PNG and JSON cards (V1 to V3), ZIP files, links from Chub and RisuRealm. From SillyTavern you can take over cards, personas and chats.
- **Build characters.** Write one sentence, let the local model draft each field, then change what you like. The preview shows the token cost before you save.
- **Find a model.** The catalog has 55 roleplay models, sorted for your PC and for what you ask, like "long adventures in English". A benchmark finds the best settings.
- **Play as someone.** Personas hold your name, pronouns, look and background, for the whole app or a single chat.
- **Use your language.** English, German, Spanish and Russian, for the interface and the replies.
- **Undo mistakes.** Deleted things can come back, and the database is backed up daily and before every update.

There are six colour themes and five start screens. <kbd>Ctrl</kbd> <kbd>K</kbd> searches everything, and chats export as Markdown, text or SillyTavern `.jsonl`.

**In the next version** (already in this repository, not in the download yet): group chats, lorebooks, a memory for long stories, reply suggestions, reading aloud and statistics.

<details>
<summary><b>More screenshots</b></summary>
<br>

<p align="center">
  <img src="docs/images/readme/start-d3be99c6.webp" alt="Left: the welcome tour on the first start with the four languages to pick from. Right: the card builder with fields the local model drafted for a retired cartographer." width="100%">
</p>

<p align="center">
  <img src="docs/images/readme/look-fd7b66e1.webp" alt="Left: the appearance panel of a chat with an airship captain in the light Paper theme, with the ready-made backgrounds. Right: the character library with portraits, tag filters and sorting." width="100%">
</p>

<p align="center">
  <img src="docs/images/readme/models-ebc56f3c.webp" alt="Left: model suggestions for a simulated PC with a 12 GB graphics card, ranked for the sentence typed into the purpose field. Right: the card builder's preview with the library card, the first message and the token estimate." width="100%">
</p>

<p align="center">
  <img src="docs/images/readme/languages-7ab1505d.webp" alt="The home screen on a phone in English, German, Spanish and Russian." width="100%">
</p>

</details>

## Download

Get it from the [release page](https://github.com/Lampe332/lorelamp/releases). Version 0.2.0 came out under the old name, Lorelamp, so the files and the app itself still carry it.

| File | What it is |
|---|---|
| `Lorelamp-0.2.0-setup.exe` | The installer for Windows |
| `Lorelamp-0.2.0-portable.exe` | The same app without installing. Both use the same data folder |
| `Lorelamp-0.2.0.apk` | The Android remote |
| `SHA256SUMS.txt` | Checksums, to compare with `Get-FileHash <file>` in PowerShell |

The app isn't signed yet, so Windows SmartScreen warns on the first start. Click *More info*, then *Run anyway*.

**Your PC:** Windows 10 or 11 (64-bit) and 2 to 20 GB of disk space per model. NVIDIA, AMD and Intel cards work, and more video memory means larger models. Without a graphics card, small models run on the CPU, only slower. Windows 11 already has the WebView2 runtime Rondo needs; the installer fetches it if it's missing.

## Quick start

1. Run the setup or the portable EXE. A short tour opens.
2. Click *Set up a model*. Rondo scans your PC, downloads the matching llama.cpp build and lists models that fit. Pick one, or use GGUF files you already have (it finds LM Studio's folder by itself).
3. Import a character or build one, then start a chat. The character speaks first.

## Phone and tablet

The phone is a remote. The model and your chats stay on the PC, which has to be on and in the same Wi-Fi.

1. On the PC, open *Settings → Phone*, switch on *Phones may connect* and allow it in the Windows firewall.
2. On Android 7 or newer (64-bit ARM), install the APK and scan the QR code, or type the 6-digit code. On an iPhone, scan the code with the camera and use the browser.

The connection is plain HTTP protected by a key in the QR code. Use it at home, not on public Wi-Fi. *Disconnect all phones* locks every phone out and renews the code.

## Privacy

No account, no telemetry. Your data stays in one folder on your PC, and *Settings → General* opens it. Rondo goes online only when you ask it to: to look up or download an engine (GitHub) or a model (Hugging Face), or to fetch a card or picture from a link you paste. After the setup you can chat offline. [SECURITY.md](SECURITY.md) explains how the phone connection is protected.

## Questions

**Can I use OpenAI, Claude or another online model?** No. Rondo only runs local models, any GGUF file llama.cpp can load.

**Does the SillyTavern import change my files?** No, it only reads them. Chats keep every alternative reply.

**Mac or Linux?** Not for now, the PC app is Windows only.

**Something broke?** Open an [issue](https://github.com/Lampe332/lorelamp/issues) and attach the log from *Settings → Logs → Export*. It holds clicks, screens and errors, never message or card text.

## Build from source

You need Rust (stable, MSVC) and Node.js 22 or newer.

```powershell
cd apps/web; npm ci; npm run build; cd ../..   # the interface, embedded into the EXE
cargo build --release -p rp-desktop            # -> target/release/rp-desktop.exe
```

The Rust code is in `crates/`, the React interface in `apps/web`, the Windows and Android apps in `apps/desktop` and `apps/mobile`. `scripts/release-android.ps1` builds the APK with your own signing key. Names like `rp-core` and the data folder `rp-app` come from the working title and stay, so existing data keeps working.

## Contributing

Bug reports, ideas and pull requests are welcome. For anything bigger than a small fix, open an issue first. [CONTRIBUTING.md](CONTRIBUTING.md) has the tests and rules, [docs/i18n.md](docs/i18n.md) covers translations, and security problems go through [SECURITY.md](SECURITY.md).

## Credits and license

Built on [llama.cpp](https://github.com/ggml-org/llama.cpp), [Tauri](https://tauri.app), [axum](https://github.com/tokio-rs/axum), [Tokio](https://tokio.rs), [rusqlite](https://github.com/rusqlite/rusqlite), [React](https://react.dev) and [Vite](https://vite.dev). Models come from [Hugging Face](https://huggingface.co), and cards follow the [character card spec](https://github.com/malfoyslastname/character-card-spec-v2). Rondo is not affiliated with any of them, nor with [SillyTavern](https://github.com/SillyTavern/SillyTavern).

Licensed under the [AGPL-3.0](LICENSE).
