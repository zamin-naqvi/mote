#!/usr/bin/env bash
# Builds Mote for macOS on Apple silicon and packages dist/Mote-<version>-macos-arm64.dmg.
# Run on a Mac (macOS 13+, Xcode command line tools, CMake, Rust) from the repository root:
#   bash scripts/build-macos.sh
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
export MACOSX_DEPLOYMENT_TARGET=13.0
WORK=${MOTE_WORK:-$ROOT/target/macos-pkg}
DL=$WORK/downloads
APP=$WORK/Mote.app
RES=$APP/Contents/Resources
JOBS=$(sysctl -n hw.ncpu)
mkdir -p "$DL"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$RES/runtime/whisper" "$RES/runtime/sd" "$RES/runtime/tts" "$RES/models/whisper"
fetch() { # url file sha256
  local out="$DL/$2"
  if [ ! -f "$out" ] || ! echo "$3  $out" | shasum -a 256 -c --status; then
    curl -fL --retry 5 -sS -o "$out.part" "$1"
    echo "$3  $out.part" | shasum -a 256 -c --status || { echo "Checksum mismatch for $2" >&2; exit 1; }
    mv "$out.part" "$out"
  fi
}
# llama.cpp with Metal.
fetch https://github.com/ggml-org/llama.cpp/releases/download/b13718/llama-b13718-bin-macos-arm64.tar.gz llama.tar.gz 51e7cdb802fd2cf885bee0ef85ae0af97c4d39527b25d0cc19825ac86fbfd852
rm -rf "$DL/llama" && mkdir -p "$DL/llama" && tar -xzf "$DL/llama.tar.gz" -C "$DL/llama"
LB=$(dirname "$(find "$DL/llama" -name llama-server -type f | head -1)")
cp -a "$LB/llama-server" "$LB/llama-quantize" "$RES/runtime/"
find "$LB" -maxdepth 1 -name '*.dylib' -exec cp -a {} "$RES/runtime/" \;
cp "$LB/LICENSE" "$RES/runtime/LICENSE-llama.cpp.txt"
# llama-finetune for Training (not in the release), built from the same tag.
fetch https://github.com/ggml-org/llama.cpp/archive/refs/tags/b13718.tar.gz llama-src.tar.gz d1d8bf866093d62578e051050ffcdfce8c35a090a8c70756532774cf50176cb0
rm -rf "$DL/llama-src" && mkdir -p "$DL/llama-src" && tar -xzf "$DL/llama-src.tar.gz" -C "$DL/llama-src" --strip-components=1
# Chat templates use special tokens; tokenize them as tokens, not plain text.
sed -i '' 's/common_tokenize(ctx, params.prompt, true)/common_tokenize(ctx, params.prompt, true, true)/' "$DL/llama-src/examples/training/finetune.cpp"
cmake -S "$DL/llama-src" -B "$DL/llama-src/build" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DGGML_METAL=ON -DGGML_METAL_EMBED_LIBRARY=ON \
  -DLLAMA_CURL=OFF -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_SERVER=OFF >/dev/null
cmake --build "$DL/llama-src/build" --target llama-finetune -j "$JOBS" >/dev/null
cp "$DL/llama-src/build/bin/llama-finetune" "$RES/runtime/"
# whisper.cpp for voice input (no macOS binary is published), static with Metal.
fetch https://github.com/ggml-org/whisper.cpp/archive/refs/tags/b5907.tar.gz whisper-src.tar.gz 6896da37782405144d9c26160d51bac9eca265dfe6b15c744b25342aa46fd56b
rm -rf "$DL/whisper-src" && mkdir -p "$DL/whisper-src" && tar -xzf "$DL/whisper-src.tar.gz" -C "$DL/whisper-src" --strip-components=1
cmake -S "$DL/whisper-src" -B "$DL/whisper-src/build" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DGGML_METAL=ON -DGGML_METAL_EMBED_LIBRARY=ON \
  -DWHISPER_BUILD_TESTS=OFF -DWHISPER_SDL2=OFF >/dev/null
cmake --build "$DL/whisper-src/build" --target whisper-cli -j "$JOBS" >/dev/null
cp "$DL/whisper-src/build/bin/whisper-cli" "$RES/runtime/whisper/"
cp "$DL/whisper-src/LICENSE" "$RES/runtime/whisper/LICENSE-whisper.cpp.txt"
# stable-diffusion.cpp for Image studio, static with Metal (the published Mac build needs macOS 26).
if [ ! -d "$DL/sd-src" ]; then git clone -q --depth 1 --branch master-1307-0a45f1e --recursive https://github.com/leejet/stable-diffusion.cpp "$DL/sd-src"; fi
cmake -S "$DL/sd-src" -B "$DL/sd-src/build" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DSD_METAL=ON -DSD_BUILD_SHARED_LIBS=OFF >/dev/null
cmake --build "$DL/sd-src/build" --target sd-cli -j "$JOBS" >/dev/null 2>&1 || cmake --build "$DL/sd-src/build" --target sd -j "$JOBS" >/dev/null
SDB=$(find "$DL/sd-src/build" -type f \( -name sd-cli -o -name sd \) -perm -u+x | head -1)
cp "$SDB" "$RES/runtime/sd/sd-cli"
cp "$DL/sd-src/LICENSE" "$RES/runtime/sd/LICENSE-stable-diffusion.cpp.txt"
# The CPU-only image runtime is the same binary on a Mac; Metal falls back to the CPU itself.
ln -sf sd "$RES/runtime/sd-cpu"
# sherpa-onnx for Voice studio.
fetch https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-osx-arm64-shared.tar.bz2 sherpa.tar.bz2 c90764fa60b1a9df34e67e2770a41d1f55e7e412c0f8a38cf43415b5ab8e028e
rm -rf "$DL/sherpa" && mkdir -p "$DL/sherpa" && tar -xjf "$DL/sherpa.tar.bz2" -C "$DL/sherpa"
SH=$(find "$DL/sherpa" -maxdepth 1 -mindepth 1 -type d | head -1)
cp -a "$SH/bin/sherpa-onnx-offline-tts" "$RES/runtime/tts/"
find "$SH/lib" -maxdepth 1 -name '*.dylib' -exec cp -a {} "$RES/runtime/tts/" \;
curl -fsSL https://raw.githubusercontent.com/k2-fsa/sherpa-onnx/v2.0.4/LICENSE -o "$RES/runtime/tts/LICENSE-sherpa-onnx.txt"
# Helper binaries look for their dylibs next to themselves.
for b in "$RES/runtime/llama-server" "$RES/runtime/llama-quantize" "$RES/runtime/tts/sherpa-onnx-offline-tts"; do
  install_name_tool -add_rpath @executable_path "$b" 2>/dev/null || true
done
# Built-in Whisper model.
fetch https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin ggml-base-q5_1.bin 422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898
cp "$DL/ggml-base-q5_1.bin" "$RES/models/whisper/"
# The app.
cargo build --release --locked
cp target/release/mote "$APP/Contents/MacOS/mote"
cp README.md LICENSE.md PRIVACY.md TERMS.md THIRD_PARTY_NOTICES.md "$RES/"
# Icon.
ICONSET=$WORK/Mote.iconset
rm -rf "$ICONSET" && mkdir -p "$ICONSET"
for s in 16 32 64 128 256 512; do
  sips -z $s $s docs/logo.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) docs/logo.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$RES/Mote.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Mote</string>
<key>CFBundleDisplayName</key><string>Mote</string>
<key>CFBundleIdentifier</key><string>com.zamin-naqvi.mote</string>
<key>CFBundleVersion</key><string>$VERSION</string>
<key>CFBundleShortVersionString</key><string>$VERSION</string>
<key>CFBundleExecutable</key><string>mote</string>
<key>CFBundleIconFile</key><string>Mote</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSMicrophoneUsageDescription</key><string>Mote transcribes your voice on this Mac. Audio is never uploaded.</string>
</dict></plist>
PLIST
# Ad-hoc signature (Apple silicon requires every binary to be signed).
find "$RES/runtime" -type f \( -perm -u+x -o -name '*.dylib' \) -exec codesign --force --sign - {} \;
codesign --force --sign - "$APP"
mkdir -p dist
OUT=dist/Mote-$VERSION-macos-arm64.dmg
rm -f "$OUT"
hdiutil create -volname Mote -srcfolder "$APP" -ov -format UDZO "$OUT" >/dev/null
shasum -a 256 "$OUT"
