<p align="center">
  <img src="docs/images/readme/banner-deda07bb.webp" alt="Rondo: roleplay with AI characters on your own PC." width="100%">
</p>

<p align="center">
  Chat with characters while the model runs on your own graphics card.<br>
  No account, no subscription. A Windows app, with a phone remote over Wi-Fi.
</p>

<p align="center">
  <a href="https://github.com/Lampe332/rondo/releases"><img src="https://img.shields.io/badge/download-0.3.0%20beta-9fdcc0?style=flat-square&labelColor=0e372e" alt="Download the latest release"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-9fdcc0?style=flat-square&labelColor=0e372e" alt="Windows 10 or 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-9fdcc0?style=flat-square&labelColor=0e372e" alt="License: AGPL-3.0"></a>
</p>

<p align="center">
  <a href="#download">Download</a> &nbsp;·&nbsp;
  <a href="#quick-start">Quick start</a> &nbsp;·&nbsp;
  <a href="#privacy">Privacy</a> &nbsp;·&nbsp;
  <a href="CHANGELOG.md">Changelog</a>
</p>

Bring your character cards or build new ones. Rondo sets up [llama.cpp](https://github.com/ggml-org/llama.cpp), suggests a model your graphics card can handle, and keeps every story on your own disk. It's a beta, made by one person.

<p align="center">
  <img src="docs/images/readme/desktop-94a26756.webp" alt="Two desktop screens. Left: the home screen with the last story up front and six character portraits below. Right: a chat with a botanist on a space station in messenger layout, her portrait large beside the chat." width="100%">
</p>

<p align="center">
  <img src="docs/images/readme/devices-66e335f9.webp" alt="Rondo on a tablet, with the character and her chats beside the story, and on two phones: the same chat, and the character library with search and stars." width="100%">
</p>

<p align="center"><sub>The characters are made up for these pictures. A small model on a CPU wrote every reply.</sub></p>

## What you can do

- **Chat:** regenerate, continue, edit, rewind or branch off. Several layouts, six themes, 16 backgrounds or your own.
- **Group chats:** several characters in one chat, answering by themselves or when you tap them.
- **Lorebooks and memory:** facts that come up at the right moment, and a summary when a story gets too long for the model.
- **Import:** cards as PNG, JSON or ZIP, links from Chub and RisuRealm, and your cards, personas and chats from SillyTavern.
- **Build characters:** write one sentence and let the local model draft the rest.
- **Find a model:** 55 roleplay models in the catalog, sorted for your PC and what you ask for.
- **Personas:** who you play, for the whole app or a single chat.
- **Languages:** English, German, Spanish and Russian, for the interface and the replies.
- **Extras:** suggestions when you are stuck, replies read aloud, statistics.
- **Safety net:** undo for deleted things, and a daily backup.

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

Get it from the [release page](https://github.com/Lampe332/rondo/releases). Rondo was called Lorelamp up to 0.2.0.

| File | What it is |
|---|---|
| `Rondo-0.3.0-setup.exe` | Installer for Windows 10 and 11 (64-bit) |
| `Rondo-0.3.0-portable.exe` | The same app without installing |
| [`Lorelamp-0.2.0.apk`](https://github.com/Lampe332/rondo/releases/tag/v0.2.0) | Phone remote for Android 7 or newer (64-bit ARM), still under the old name |
| `SHA256SUMS.txt` | Checksums of the files |

The app isn't signed yet, so Windows SmartScreen warns you. Click *More info*, then *Run anyway*.

NVIDIA, AMD and Intel cards work, and more video memory means larger models. Without a graphics card, small models run on the CPU, only slower. Plan 2 to 20 GB of disk space per model.

## Quick start

1. Start Rondo. A short tour opens.
2. Click *Set up a model* and pick one that fits, or use GGUF files you already have.
3. Import or build a character and start a chat.

**Phone or tablet:** switch on *Settings → Phone → Phones may connect* on the PC, then scan the QR code with the Android app or an iPhone's camera. The PC has to be on and in the same Wi-Fi. The connection is plain HTTP with a key, so use it at home, not on public Wi-Fi.

## Privacy

No account, no telemetry. Your data stays in one folder on your PC. Rondo goes online only when you ask it to: for an engine (GitHub), a model (Hugging Face), or a card or picture from a link you paste. After the setup you can chat offline. More in [SECURITY.md](SECURITY.md).

## Good to know

- Rondo only runs local models. OpenAI, Claude and other online services don't work with it.
- The SillyTavern import only reads your files.
- There is no Mac or Linux version.
- Something broke? Open an [issue](https://github.com/Lampe332/rondo/issues) and attach the log from *Settings → Logs → Export*. It never holds message or card text.

## Build from source

You need Rust (stable, MSVC) and Node.js 22 or newer.

```powershell
cd apps/web; npm ci; npm run build; cd ../..
cargo build --release -p rp-desktop   # -> target/release/rp-desktop.exe
```

Pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) has the rules, [docs/i18n.md](docs/i18n.md) covers translations.

## Credits and license

Built on [llama.cpp](https://github.com/ggml-org/llama.cpp), [Tauri](https://tauri.app), [axum](https://github.com/tokio-rs/axum), [SQLite](https://sqlite.org) and [React](https://react.dev). Not affiliated with them, [Hugging Face](https://huggingface.co) or [SillyTavern](https://github.com/SillyTavern/SillyTavern). Licensed under the [AGPL-3.0](LICENSE).
