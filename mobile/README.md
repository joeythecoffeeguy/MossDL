# MossDL for Android

A phone build of MossDL that runs the same Rust download engine (`transfer-core`) and
control plane as the desktop app. There is no Python engine on the phone.

## What works

- Direct file links, including archives (`.zip`, `.rar`, `.7z`, ...). Archives are not extracted.
- Pause, resume, remove, delete file. Downloads that do not fit the concurrency limit wait.
- Downloads continue in the background with a notification.
- "Share" a link from another app to MossDL.
- Files are saved to `Download/MossDL`.

Not yet: site plugins, `yt-dlp`, `gallery-dl`, Explore, captchas, settings.
Requires Android 11 or newer.

## Build

Needs Rust with the Android target, the Android SDK and NDK, a JDK and Node.

```sh
export ANDROID_HOME=... NDK_HOME=...
rustup target add aarch64-linux-android
npm ci
npm run apk          # phones (arm64)
npm run apk x86_64   # emulator
```

The APK lands in `src-tauri/gen/android/app/build/outputs/apk/universal/release/`.

It is signed with the build machine's **debug key**. A build from another machine cannot
update an installed one (uninstall first). Use your own key before giving it to anyone.

## Test

The integration test drives the engine on the computer against a local server:

```sh
cargo build --release --manifest-path ../src-tauri/crates/transfer-core/Cargo.toml
MOSSDL_TRANSFER_CORE="$PWD/../src-tauri/target/release/transfer-core" \
  cargo test --manifest-path core/Cargo.toml
```

## Known limits

- A file left in `Download/MossDL` by an earlier install is hidden from a new one and can
  block a download with the same name. Delete it, then tap Resume.
- Android does not report file creation times, so resume there checks the server's version
  tag and the file length only.
- Android 15 limits background data transfer to 6 hours a day.

## License

GPL-3.0, like the rest of MossDL. Anyone you give the app to must be able to get its source.
