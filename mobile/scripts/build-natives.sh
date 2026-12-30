#!/usr/bin/env bash
# Builds what yt-dlp needs on the phone: CPython, QuickJS, ffmpeg and the engine's
# Python packages. Output goes into the Android project (not committed).
#   scripts/build-natives.sh [aarch64|x86_64]
# Needs NDK_HOME, uv, curl, zip.
set -euo pipefail
cd "$(dirname "$0")/.."
mobile="$PWD"
arch="${1:-aarch64}"
case "$arch" in
  aarch64) abi=arm64-v8a; py_sha=38bbe77d3167b5cd554e03b1021324926f09f3825202b065951dd7638e9c37e5 ;;
  x86_64) abi=x86_64; py_sha=e04eb26607627e68d148f89de793372f54a345c91b13628567f24abcdd3bfa3e ;;
  *) echo "unknown arch: $arch" >&2; exit 1 ;;
esac
PY=3.14.6 QJS=2026-06-04 FFMPEG=9.1
triple="$arch-linux-android"
tc="$NDK_HOME/toolchains/llvm/prebuilt/$(uname -s | tr '[:upper:]' '[:lower:]')-x86_64/bin"
cc="$tc/${triple}30-clang"
# Phones with 16 KB memory pages refuse libraries aligned for 4 KB.
page=-Wl,-z,max-page-size=16384
work="${MOSSDL_NATIVE_DIR:-$mobile/target/natives}"
dl="$work/dl"; out="$work/$arch"
libs="$mobile/src-tauri/gen/android/app/src/main/jniLibs/$abi"
assets="$mobile/src-tauri/gen/android/app/src/main/assets"
mkdir -p "$dl" "$out" "$libs" "$assets"

fetch() { # url file sha256
  [ -f "$dl/$2" ] || curl -fsSL -o "$dl/$2" "$1"
  echo "$3  $dl/$2" | sha256sum -c --quiet
}
fetch "https://www.python.org/ftp/python/$PY/python-$PY-$triple.tar.gz" "python-$arch.tar.gz" "$py_sha"
fetch "https://bellard.org/quickjs/quickjs-$QJS.tar.xz" quickjs.tar.xz b376e839b322978313d929fd20663b11ba58b75df5a46c126dd19ea2fa70ad2a
fetch "https://ffmpeg.org/releases/ffmpeg-$FFMPEG.tar.xz" ffmpeg.tar.xz 1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433

# ── CPython ────────────────────────────────────────────────────────────
rm -rf "$out/python" && mkdir -p "$out/python" && tar xzf "$dl/python-$arch.tar.gz" -C "$out/python"
prefix="$out/python/prefix"
cp "$prefix"/lib/lib{python3.14,crypto_python,ssl_python,sqlite3_python}.so "$libs/"
# The interpreter itself, shipped as a "library" so Android will run it.
printf '#include <Python.h>\nint main(int c, char **v) { return Py_BytesMain(c, v); }\n' > "$out/launcher.c"
"$cc" -O2 "$page" -I"$prefix/include/python3.14" "$out/launcher.c" -L"$prefix/lib" -lpython3.14 -o "$libs/libpyexec.so"

# ── QuickJS (runs YouTube's player JavaScript for yt-dlp) ──────────────
if [ ! -x "$out/qjs" ]; then
  rm -rf "$work/qjs-host" "$work/qjs-src" && mkdir -p "$work/qjs-host" "$work/qjs-src"
  tar xf "$dl/quickjs.tar.xz" -C "$work/qjs-host" --strip-components=1
  tar xf "$dl/quickjs.tar.xz" -C "$work/qjs-src" --strip-components=1
  make -C "$work/qjs-host" -j8 repl.c >/dev/null
  cp "$work/qjs-host/repl.c" "$work/qjs-src/"
  (cd "$work/qjs-src" && "$cc" -O2 -w "$page" -D_GNU_SOURCE -DCONFIG_VERSION="\"$QJS\"" \
    qjs.c repl.c quickjs.c quickjs-libc.c libregexp.c libunicode.c cutils.c dtoa.c -lm -ldl -o "$out/qjs")
fi
cp "$out/qjs" "$libs/libqjs.so"

# ── ffmpeg (joins video and audio; no video encoders) ──────────────────
if [ ! -x "$out/ffmpeg" ]; then
  rm -rf "$out/ffmpeg-src" && mkdir -p "$out/ffmpeg-src" && tar xf "$dl/ffmpeg.tar.xz" -C "$out/ffmpeg-src" --strip-components=1
  asm=(); [ "$arch" = x86_64 ] && asm=(--disable-x86asm)
  (cd "$out/ffmpeg-src" && ./configure --target-os=android --arch="$arch" --enable-cross-compile \
    --cc="$cc" --nm="$tc/llvm-nm" --ar="$tc/llvm-ar" --ranlib="$tc/llvm-ranlib" --strip="$tc/llvm-strip" \
    --enable-version3 --enable-openssl "${asm[@]}" \
    --extra-cflags="-I$prefix/include" --extra-ldflags="-L$prefix/lib $page" --extra-libs="-lssl_python -lcrypto_python" \
    --disable-autodetect --disable-doc --disable-ffplay --disable-ffprobe --disable-everything \
    --enable-zlib \
    --enable-protocol=file,pipe,tcp,tls,http,https,httpproxy,crypto \
    --enable-demuxer=mov,matroska,hls,mpegts,aac,mp3,ogg,flac,wav,concat,ffmetadata \
    --enable-muxer=mp4,ipod,matroska,webm,mp3,opus,ogg,flac,wav,adts,ffmetadata,null \
    --enable-parser=h264,hevc,vp9,av1,aac,opus,vorbis,mpegaudio,flac \
    --enable-bsf=aac_adtstoasc,h264_mp4toannexb,hevc_mp4toannexb,vp9_superframe,extract_extradata \
    --enable-decoder=aac,opus,vorbis,mp3,flac,pcm_s16le,h264,hevc,vp8,vp9,av1 \
    --enable-encoder=aac,flac,pcm_s16le \
    --enable-filter=aresample,aformat,anull,atrim,concat,trim,null,format >"$out/ffmpeg-configure.log" \
    && make -j8 >"$out/ffmpeg-make.log" 2>&1)
  cp "$out/ffmpeg-src/ffmpeg" "$out/ffmpeg"
fi
cp "$out/ffmpeg" "$libs/libffmpeg.so"
"$tc/llvm-strip" "$libs"/lib{pyexec,qjs,ffmpeg}.so

# ── Python home: standard library, packages, and MossDL's engine ───────
home="$out/home"; rm -rf "$home" && mkdir -p "$home/lib"
cp -R "$prefix/lib/python3.14" "$home/lib/"
(cd "$home/lib/python3.14" && rm -rf test idlelib tkinter turtledemo ensurepip pydoc_data config-* \
  && find . -name __pycache__ -prune -exec rm -rf {} +)
site="$home/lib/python3.14/site-packages"
uv venv -q --allow-existing --python "$PY" "$work/hostpy"
uv pip install -q --python "$work/hostpy/bin/python" --target "$site" --no-deps -r "$mobile/scripts/python-requirements.txt"
# uv picks wheels for this computer; drop their compiled speed-ups (each has a pure Python twin).
find "$site" -name '*.so' -delete

# pycryptodome has no Android package, so compile it against the Android Python.
if [ ! -d "$out/crypto/Crypto" ]; then
  rm -rf "$out/crypto-src" && mkdir -p "$out/crypto-src" "$out/crypto"
  url=https://files.pythonhosted.org/packages/source/p/pycryptodome
  ver=$(sed -n 's/^# pycryptodome==//p' "$mobile/scripts/python-requirements.txt")
  fetch "$url/pycryptodome-$ver.tar.gz" pycryptodome.tar.gz 693d42605003de166ce91f4b0eaf1d952a20e32f0c1f723e73913cc9b9410d3d
  tar xzf "$dl/pycryptodome.tar.gz" -C "$out/crypto-src" --strip-components=1
  (cd "$out/crypto-src" && uv venv -q --allow-existing --python "$PY" .venv && uv pip install -q --python .venv setuptools \
    && _PYTHON_HOST_PLATFORM="android-$arch" \
       _PYTHON_SYSCONFIGDATA_NAME="_sysconfigdata__android_$triple" \
       PYTHONPATH="$prefix/lib/python3.14" \
       CC="$cc" LDSHARED="$cc -shared $page" CFLAGS="-I$prefix/include/python3.14" LDFLAGS="-L$prefix/lib -lpython3.14" \
       .venv/bin/python setup.py -q build --build-lib "$out/crypto" >"$out/crypto.log" 2>&1)
fi
cp -R "$out/crypto/Crypto" "$site/"
rm -rf "$site"/Crypto/SelfTest "$site"/bin

repo="$mobile/.."
mkdir -p "$home/app"
(cd "$repo" && git ls-files engine plugins | grep -v '/tests\?/' | xargs -I{} cp --parents {} "$home/app/")
rm -f "$assets/python.zip"
(cd "$home" && zip -qr9 "$assets/python.zip" .)
echo "natives ready for $arch"
