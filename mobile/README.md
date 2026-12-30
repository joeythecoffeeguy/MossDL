# MossDL for Android

A phone build of MossDL that runs the **desktop Python engine** (`engine/`, `plugins/`, `yt-dlp`,
`gallery-dl`) and the Rust download engine (`transfer-core`) unchanged. CPython, `ffmpeg` and
QuickJS are bundled in the APK; nothing else needs to be installed.

## What works

- Direct file links. Archives are saved, not extracted.
- Video and audio pages through `yt-dlp` and MossDL's site plugins, with a quality or audio-only choice.
- Pause, resume, remove, delete file. Downloads continue in the background with a notification.
- "Share" a link from another app to MossDL.
- "Update yt-dlp" uses the desktop engine's updater. Sites change often; try it when one stops working.
- Files are saved to `Download/MossDL`.

Not yet: Explore, the captcha browser, sign-in cookies, settings, MP3 conversion.
Requires Android 11 or newer.

Some sites, YouTube among them, may answer "sign in to confirm you're not a bot" on some
networks. The phone app has no way to supply cookies for that yet.

## Build

Needs Rust with the Android target, the Android SDK and NDK, a JDK, Node, `uv`, `curl` and `zip`.

```sh
export ANDROID_HOME=... NDK_HOME=...
rustup target add aarch64-linux-android
npm ci
npm run apk          # phones (arm64)
npm run apk x86_64   # emulator
```

`scripts/build-natives.sh` (run by `npm run apk`) downloads CPython, QuickJS, FFmpeg and
pycryptodome, checks their SHA-256 and builds them for the phone. The Python packages are
pinned in `scripts/python-requirements.txt`.

The APK lands in `src-tauri/gen/android/app/build/outputs/apk/universal/release/`.

It is signed with the build machine's **debug key**. A build from another machine cannot
update an installed one (uninstall first). Use your own key before giving it to anyone.

## Test

The integration test drives the real Python engine on the computer against a local server.
It needs a Python with the engine's requirements installed:

```sh
cargo build --release --manifest-path ../src-tauri/crates/transfer-core/Cargo.toml
MOSSDL_PYTHON=/path/to/venv/bin/python \
MOSSDL_TRANSFER_CORE="$PWD/../src-tauri/target/release/transfer-core" \
  cargo test --manifest-path core/Cargo.toml
```

## Known limits

- The first launch after an install is slow while Python's files are unpacked.
- A file left in `Download/MossDL` by an earlier install is hidden from a new one and can
  block a download with the same name. Delete it, then tap Resume.
- Android does not report file creation times, so resume there checks the server's version
  tag and the file length only.
- Android 15 limits background data transfer to 6 hours a day.
- Google Play does not accept apps that download from YouTube.

## License

GPL-3.0, like the rest of MossDL. The APK also carries CPython (PSF), FFmpeg (LGPL v3),
QuickJS (MIT), OpenSSL, SQLite and the Python packages under their own licenses. Anyone you
give the app to must be able to get its source.
