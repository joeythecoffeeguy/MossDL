#!/usr/bin/env bash
# Builds the Android APK. Needs ANDROID_HOME, NDK_HOME, Rust and Java 17 or newer.
#   scripts/build-apk.sh [aarch64|x86_64]   (aarch64 is what phones use)
set -euo pipefail
cd "$(dirname "$0")/.."
arch="${1:-aarch64}"
case "$arch" in
  aarch64) abi=arm64-v8a ;;
  x86_64) abi=x86_64 ;;
  *) echo "unknown arch: $arch" >&2; exit 1 ;;
esac
triple="$arch-linux-android"
rustup target add "$triple"
bin="$NDK_HOME/toolchains/llvm/prebuilt/$(uname -s | tr '[:upper:]' '[:lower:]')-x86_64/bin"
var="$(echo "$triple" | tr '-' '_')"
export "CC_$var=$bin/${triple}30-clang" "AR_$var=$bin/llvm-ar"
export "CARGO_TARGET_$(echo "$var" | tr '[:lower:]' '[:upper:]')_LINKER=$bin/${triple}30-clang"

# The engine is shipped as a "library" so Android unpacks it where it may be run.
target="${CARGO_TARGET_DIR:-$PWD/../src-tauri/target}"
CARGO_TARGET_DIR="$target" cargo build --release --locked --manifest-path ../src-tauri/Cargo.toml -p transfer-core --target "$triple"
libs="src-tauri/gen/android/app/src/main/jniLibs/$abi"
mkdir -p "$libs"
cp "$target/$triple/release/transfer-core" "$libs/libtransfer_core.so"

npx tauri android build --apk --target "$arch"
