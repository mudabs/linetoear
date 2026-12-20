# Line to Ear

**Highlight text. Hear it aloud.**

Line to Ear is a small Windows tray app. Select text in almost any app, press
**Ctrl+Alt+R**, and a compact player reads it to you. It never takes focus
from what you are doing. Reading works offline with a bundled neural voice,
or, if you opt in, with expressive Azure voices that can sound sad, cheerful
or excited.

> The 15-second demo (one selection read in two deliveries) is recorded
> locally and attached to the README separately. Generated audio and video are
> kept out of Git on purpose. See [Recording the demo](#recording-the-demo).

## Features

- **Global shortcuts.** Read selection: `Ctrl+Alt+R`. Read clipboard:
  `Ctrl+Alt+Shift+R`. Both can be changed in Settings. If a shortcut is taken
  by another app, Line to Ear falls back to an alternative and tells you.
- **Selection capture through Windows UI Automation.** Nothing is copied over
  your clipboard.
- **A floating player that never steals focus.** You get pause/resume,
  replay the current sentence, speed −/+ and stop, plus hotkeys while it is
  playing:
  - `Ctrl+Alt+P`: pause
  - `Ctrl+Alt+B`: replay
  - `Ctrl+Alt+X`: stop
  - `Ctrl+Alt+=` / `Ctrl+Alt+-`: speed up / slow down

  It appears at the bottom of the monitor your cursor is on, and is DPI-aware.
- **Starts fast.** The first sentence is spoken while the rest is still
  being generated. A new selection, or Stop, cancels the current read
  immediately and discards any audio that arrives late.
- **Offline voice.** [Kokoro 82M](https://huggingface.co/hexgrad/Kokoro-82M)
  runs on the CPU through [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx).
  It comes with 7 starter voices (US and UK, female and male). The one-time
  download (334 MB) is managed in the app, with checksum verification. You
  can also remove it there.
- **Expressive voices (optional): Azure AI Speech.**
  - You bring your own key and region.
  - The key is stored in **Windows Credential Manager**, never in a file.
  - Voice and Delivery are chosen separately, and only the styles a voice
    actually supports are offered.
  - The Ava audition plays *"I did not expect to see you here."* as Natural
    and as Sad.
  - Text is escaped into SSML word for word.
  - The player shows **"Azure · sent to cloud"** whenever text leaves your PC.
  - If Azure is unreachable, rejects the key or runs out of quota, you can
    finish the read with the local voice (one click, or automatically).

## Install

Download the installer, `Line to Ear_x.y.z_x64-setup.exe`. Until signed
releases are published, it comes from the latest
[CI run](../../actions/workflows/ci.yml) artifacts. The installer is
per-user and needs no admin rights.

On first start, Settings opens on **Offline voices**. Click
**Download voices** once, and after that reading works with no internet
connection.

> **Unsigned builds and Smart App Control.** The installer is not code-signed
> yet. On Windows 11 with Smart App Control turned on, Windows will refuse to
> run it. SmartScreen may also warn on other machines. Signed releases (an
> Authenticode certificate or Azure Trusted Signing) are planned. Until then,
> build from source, or run it on a machine where Smart App Control is off.

### Where data lives

| What | Where |
| --- | --- |
| Settings | `%APPDATA%\com.linetoear.app\settings.json` |
| Voice model | `%LOCALAPPDATA%\com.linetoear.app\models\` |
| Logs and latency log | `%LOCALAPPDATA%\com.linetoear.app\logs\` |
| Azure key | Windows Credential Manager, entry `line-to-ear` |

## Azure setup (optional)

1. Create a **Speech** resource in the Azure portal. The free F0 tier
   includes 0.5 M neural characters per month.
2. In Line to Ear, open **Settings → Expressive (Azure)**. Read the privacy
   note and tick the consent box.
3. Enter your **region** (for example `eastus`) and paste a **key**. The key
   is saved straight to Credential Manager and only shown masked afterwards.
4. Click **Test connection**, then **Audition** to compare Ava's Natural and
   Sad deliveries.
5. Choose **Expressive (Azure)** as the provider on the General tab.

## Where capture works

UI Automation exposes selections in most modern apps:

| App | Read selection | Notes |
| --- | --- | --- |
| Notepad (Windows 11) | ✅ verified | |
| Edge / Chrome pages | expected ✅ | Chromium exposes a TextPattern. Not yet verified on this build. |
| Word, Outlook | expected ✅ | |
| PDF viewers | varies | Drawboard PDF is not yet verified. |
| Terminals, games, remote desktops, canvas apps, some Electron apps | ❌ | Use **Read clipboard**: `Ctrl+C`, then `Ctrl+Alt+Shift+R`. |

If nothing is captured, the player says so and suggests the clipboard
shortcut.

## Build from source

Prerequisites:

- Windows 10/11 x64
- [Rust](https://rustup.rs) 1.85+ with the MSVC toolchain. Install the
  Visual Studio "Desktop development with C++" workload, or Build Tools with
  *MSVC x64/x86 build tools* and a *Windows SDK*.
- Node 22+ and [pnpm](https://pnpm.io)
- WebView2 Runtime (preinstalled on Windows 11)

Run it in development:

```powershell
pnpm install
pnpm tauri dev --release
```

Build the installer, which lands in `src-tauri/target/release/bundle/nsis/`:

```powershell
pnpm tauri build
```

The `--release` flag on `dev` is deliberate. With Smart App Control on,
Windows may block some unsigned debug build-script binaries. Release-profile
builds are not affected in practice.

Checks (the same ones CI runs):

```powershell
pnpm lint; pnpm typecheck; pnpm test
cd src-tauri; cargo fmt --check; cargo clippy --release --all-targets -- -D warnings; cargo test --release
```

Developer environment variables:

- `LTE_KOKORO_DIR` points at an extracted `kokoro-multi-lang-v1_0` folder,
  instead of the managed download.
- `LTE_NO_PRELOAD=1` skips loading the model at startup, for cold-start
  measurements.

## Performance

Tested hardware: AMD Ryzen AI 7 350 (8 cores / 16 threads), 16 GB RAM,
Windows 11 Pro, Balanced power plan, on battery. Model: fp32 Kokoro v1.0 on
8 CPU threads.

| Measurement | Result |
| --- | --- |
| Model load + warm-up | 1.6–2.1 s + 0.4–0.55 s (done in the background at startup) |
| Synthesis speed | real-time factor ≈ 0.44 (a 2.6 s sentence takes ≈ 0.73 s) |
| **Warm**: request → audible speech (37-char first sentence) | **0.81 s** (Try it box); **0.89–0.97 s** via `Ctrl+Alt+R` in Notepad |
| **Cold**: model not loaded → audible speech | **2.49 s** (load + first sentence) |
| Selection capture (UI Automation) | 5–40 ms typically; 0.3–0.6 s when the focused element has no text pattern and the window is searched |

Each read is written to `latency.jsonl` in the logs folder: capture time,
first audio queued, first sample played and speech audible. The last 50 reads
are shown on the **Diagnostics** tab. The int8 model was tested and rejected:
on this CPU it was about 3× slower than fp32.

## Recording the demo

1. Select *"I did not expect to see you here."* in Notepad.
2. Press `Ctrl+Alt+R` with Azure set to Ava · Natural.
3. Switch the Delivery to Sad and press `Ctrl+Alt+R` again.

Record about 15 s with the Xbox Game Bar (`Win+Alt+R`) or OBS. Keep the file
out of the repository, which ignores audio and video formats, and attach it to
a release or to the README through GitHub's web editor.

## Licenses

Line to Ear's **source code** is [MIT](LICENSE). The components it uses
carry their own terms:

| Component | License | How it is used |
| --- | --- | --- |
| [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) weights and voices | Apache-2.0 | Downloaded at runtime from the sherpa-onnx model release. Not in Git. |
| [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) | Apache-2.0 | Statically linked |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) | MIT | Statically linked |
| [espeak-ng](https://github.com/espeak-ng/espeak-ng) | **GPL-3.0-or-later** | Statically linked through sherpa-onnx (phonemizes words missing from the lexicon). Its data is downloaded with the model. |
| Tauri, rodio, reqwest, keyring and other crates | MIT / Apache-2.0 | |
| React | MIT | |
| Azure AI Speech | Microsoft terms | Your own subscription. Text you choose to send is processed by Microsoft. |

**Binary builds combine GPL-3.0 code (espeak-ng).** Distributed installers
are therefore covered by the GPL-3.0 as a whole, and the corresponding source
is this repository. The MIT source remains usable on its own terms.

Secrets, downloaded model weights and generated audio are never committed:
see [.gitignore](.gitignore). Full notices: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
