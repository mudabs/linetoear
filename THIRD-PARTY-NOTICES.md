# Third-party notices

Line to Ear's own source code is MIT licensed (see [LICENSE](LICENSE)). It
depends on, links or downloads the components below.

## Statically linked into the Windows binary

| Component | License | Source |
| --- | --- | --- |
| sherpa-onnx 1.13.8 (C API and Rust bindings) | Apache-2.0 | https://github.com/k2-fsa/sherpa-onnx |
| ONNX Runtime | MIT | https://github.com/microsoft/onnxruntime |
| espeak-ng (built by sherpa-onnx) | GPL-3.0-or-later | https://github.com/espeak-ng/espeak-ng |
| Tauri 2 and plugins | MIT OR Apache-2.0 | https://github.com/tauri-apps/tauri |
| rodio, cpal | MIT OR Apache-2.0 | https://github.com/RustAudio |
| reqwest, rustls, keyring, arboard, windows-rs, serde, bzip2, tar, sha2 and others | MIT and/or Apache-2.0 (see each crate) | crates.io |
| React, React DOM | MIT | https://github.com/facebook/react |

Because espeak-ng is GPL-3.0-or-later and is linked into the executable, a
distributed binary of Line to Ear is a combined work under the
**GNU GPL v3.0 or later**. The complete corresponding source is this
repository, together with the sources of the components above at the versions
in `src-tauri/Cargo.lock` and `pnpm-lock.yaml`.

To produce a full per-crate license list, run:

```powershell
cargo install cargo-about; cd src-tauri; cargo about generate --format json
```

## Downloaded at runtime (not in Git, not in the installer)

| Component | License | Source |
| --- | --- | --- |
| Kokoro-82M v1.0 weights and voices (`kokoro-multi-lang-v1_0`) | Apache-2.0 | https://huggingface.co/hexgrad/Kokoro-82M, packaged by https://github.com/k2-fsa/sherpa-onnx/releases/tag/tts-models |
| espeak-ng-data | GPL-3.0-or-later | bundled in the same archive |
| Kokoro lexicons (`lexicon-us-en.txt`, `lexicon-gb-en.txt`) | Apache-2.0 (as packaged by sherpa-onnx) | same archive |

## Optional cloud service

Azure AI Speech is used only when you enable it with your own Speech resource.
Its use is governed by your agreement with Microsoft. Line to Ear sends only
the text you ask it to read, to the region you configure.
