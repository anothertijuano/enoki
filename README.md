# enoki scanner

An on-device note capture-and-OCR app for knowledge bases, named after the enoki mushroom. Scan documents, pages and photos on-device, fix the recognised text, and save the result as plain files (Markdown, HTML, chunked JSON and page images) to a folder you choose completely offline, and private by design.

Built with [Native Shell](https://nsh.dev), with on-device OCR via PP-OCRv6-tiny running on ONNX Runtime — no server, no network.

## Features

- **Scan** pages with the camera, or import **images** and **PDFs**.
- **On-device OCR** with automatic orientation and reading-order assembly (column-aware), plus auto-crop and an erase brush.
- **Review and edit** the recognised blocks — change a block's type (heading / paragraph / list / code), reorder, add or remove.
- **Manual Markdown notes** alongside your scans.
- **Draft & capture history** that persists locally, with search and bulk actions.
- **Save Capture** writes `<name>.md`, `<name>.html`, `<name>_chunks.json`, `<name>_metadata.json` and `page-N.jpg` into a folder you pick.
- **Export** shares the text files through the system share sheet.

## Structure

```text
App.tsx                 the UI (screens, navigation, state)
theme.json              the Moss & Paper design tokens (colors, fonts, radius)
nsh.json                app metadata, icon, dependencies
assets/                 fonts (Work Sans, Plus Jakarta Sans, JetBrains Mono,
                        Material Symbols) and the app icon
ext/scanner-native/     the Rust nshm crate: OCR, session model, persistence,
                        PDF text extraction and the SAF save bridge
```

The Rust crate (`ext/scanner-native`) exposes one module, `Ocr`, to `App.tsx`. Its source:

| File | Responsibility |
| --- | --- |
| `ocr.rs` | `Recognizer` (PP-OCRv6-tiny via ONNX Runtime) and `Orient` (page-orientation classifier) |
| `assemble.rs` | turns recognised lines into Markdown + layout blocks, with column-aware reading order |
| `scan.rs` | the `Session` model (scan / image / pdf / note items) and the plain-file output |
| `store.rs` | draft & capture persistence in the app's private data directory |
| `storage.rs` | Android Storage Access Framework bridge (folder picker + writes) |
| `lib.rs` | the `Ocr` nshm module |

Models live in `ext/scanner-native/models/`. `ort-sys` is vendored under `ext/scanner-native/vendor/ort-sys/` with a patch to statically link libc++ for Android (nsh does not bundle shared `.so` files).

## Build

```sh
# Type-check the TSX + Rust
nsh check

# Package for Android (arm64-v8a)
nsh package --target android --abi arm64-v8a
# → .nsh/out/enoki scanner.apk

# Run on a connected device
adb install -r ".nsh/out/enoki scanner.apk"
```

The Rust build needs the Android target (`rustup target add aarch64-linux-android`), the Android SDK/NDK, and a Rust toolchain with the Android standard library. The OCR models are bundled at build time, so no network is needed at runtime.
