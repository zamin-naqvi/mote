#!/usr/bin/env bash
# Builds Mote for Linux x86-64 and packages dist/Mote-<version>-linux-x64.tar.gz.
# Run on Ubuntu 24.04 (or WSL) from the repository root:
#   sudo apt install pkg-config build-essential libwebkit2gtk-4.1-dev libgtk-3-dev libasound2-dev libssl-dev
#   bash scripts/build-linux.sh
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
WORK=${MOTE_WORK:-$ROOT/target/linux-pkg}
DL=$WORK/downloads
STAGE=$WORK/Mote
SHA_LLAMA=9ca5934106f32a8ddaf6d73553c91fae6402bb880bc48e373e087f0de7037a81
SHA_WHISPER=a6199027fe5b4239c84171d2bca4c0ff44ec86a515494d5a39b237b212d429bd
SHA_SD_VK=1ad5020b26750e9002e33926f6bcf2f9b94e9c5c3c0e83c04da697ddec0c31e8
SHA_SD_CPU=f260e334c67355a7b40f97121d188c55a683cdb94571ff79c7d8b64293bf99d1
SHA_SHERPA=941e4d2617bd6cc7a57c0b5db13d1066cecaf1972c500e885bbfd754d441f4d0
mkdir -p "$DL"
rm -rf "$STAGE"
mkdir -p "$STAGE/runtime/whisper" "$STAGE/runtime/sd" "$STAGE/runtime/sd-cpu" "$STAGE/runtime/tts" "$STAGE/models/whisper" "$STAGE/models/image" "$STAGE/models/voice"

fetch() { # url file sha256
  local out="$DL/$2"
  if [ ! -f "$out" ] || ! echo "$3  $out" | sha256sum -c --status; then
    curl -fL --retry 5 -sS -o "$out.part" "$1"
    echo "$3  $out.part" | sha256sum -c --status || { echo "Checksum mismatch for $2" >&2; exit 1; }
    mv "$out.part" "$out"
  fi
}

# llama.cpp with Vulkan (falls back to the CPU when no Vulkan driver is present).
fetch https://github.com/ggml-org/llama.cpp/releases/download/b13718/llama-b13718-bin-ubuntu-vulkan-x64.tar.gz llama.tar.gz "$SHA_LLAMA"
rm -rf "$DL/llama" && mkdir -p "$DL/llama" && tar -xzf "$DL/llama.tar.gz" -C "$DL/llama"
LB=$(dirname "$(find "$DL/llama" -name llama-server -type f | head -1)")
cp -a "$LB/llama-server" "$STAGE/runtime/"
find "$LB" -maxdepth 1 -name '*.so*' -exec cp -a {} "$STAGE/runtime/" \;
curl -fsSL https://raw.githubusercontent.com/ggml-org/llama.cpp/b13718/LICENSE -o "$STAGE/runtime/LICENSE-llama.cpp.txt"

# whisper.cpp for voice input.
fetch https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-ubuntu-x64.tar.gz whisper.tar.gz "$SHA_WHISPER"
rm -rf "$DL/whisper" && mkdir -p "$DL/whisper" && tar -xzf "$DL/whisper.tar.gz" -C "$DL/whisper"
WB=$(dirname "$(find "$DL/whisper" -name whisper-cli -type f | head -1)")
cp -a "$WB/whisper-cli" "$STAGE/runtime/whisper/"
find "$WB" "$WB/../lib" -maxdepth 1 -name '*.so*' -exec cp -a {} "$STAGE/runtime/whisper/" \; 2>/dev/null || true
curl -fsSL https://raw.githubusercontent.com/ggml-org/whisper.cpp/b5907/LICENSE -o "$STAGE/runtime/whisper/LICENSE-whisper.cpp.txt"

# stable-diffusion.cpp for Image studio: Vulkan and CPU builds.
for kind in vulkan cpu; do
  if [ $kind = vulkan ]; then name=sd-master-0a45f1e-bin-Linux-Ubuntu-24.04-x86_64-vulkan.zip; sha=$SHA_SD_VK; dest=sd; else name=sd-master-0a45f1e-bin-Linux-Ubuntu-24.04-x86_64.zip; sha=$SHA_SD_CPU; dest=sd-cpu; fi
  fetch "https://github.com/leejet/stable-diffusion.cpp/releases/download/master-1307-0a45f1e/$name" "$name" "$sha"
  rm -rf "$DL/$dest" && mkdir -p "$DL/$dest" && (cd "$DL/$dest" && python3 -c "import zipfile,sys; zipfile.ZipFile(sys.argv[1]).extractall('.')" "$DL/$name")
  SB=$(dirname "$(find "$DL/$dest" -name sd-cli -type f | head -1)")
  cp -a "$SB/sd-cli" "$STAGE/runtime/$dest/"
  find "$SB" -maxdepth 1 \( -name '*.so*' -o -name '*.txt' \) -exec cp -a {} "$STAGE/runtime/$dest/" \;
  chmod +x "$STAGE/runtime/$dest/sd-cli"
done

# sherpa-onnx for Voice studio.
fetch https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-linux-x64-shared.tar.bz2 sherpa.tar.bz2 "$SHA_SHERPA"
rm -rf "$DL/sherpa" && mkdir -p "$DL/sherpa" && tar -xjf "$DL/sherpa.tar.bz2" -C "$DL/sherpa"
SH=$(find "$DL/sherpa" -maxdepth 1 -mindepth 1 -type d | head -1)
cp -a "$SH/bin/sherpa-onnx-offline-tts" "$STAGE/runtime/tts/"
find "$SH/lib" -maxdepth 1 -name '*.so*' -exec cp -a {} "$STAGE/runtime/tts/" \;
curl -fsSL https://raw.githubusercontent.com/k2-fsa/sherpa-onnx/v2.0.4/LICENSE -o "$STAGE/runtime/tts/LICENSE-sherpa-onnx.txt"

# Built-in Whisper model.
fetch https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin ggml-base-q5_1.bin 422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898
cp "$DL/ggml-base-q5_1.bin" "$STAGE/models/whisper/"

# The app.
cargo build --release --locked
cp target/release/mote "$STAGE/mote"
cp README.md LICENSE.md PRIVACY.md TERMS.md THIRD_PARTY_NOTICES.md "$STAGE/"
cp docs/logo.png "$STAGE/mote.png"
cp scripts/linux/install.sh "$STAGE/install.sh"
chmod +x "$STAGE/mote" "$STAGE/install.sh"
printf 'Put GGUF chat models here, or download them from Model library in Mote.\nPut extra Whisper models (ggml-*.bin) in the whisper folder.\n' > "$STAGE/models/README.txt"

mkdir -p dist
OUT=dist/Mote-$VERSION-linux-x64.tar.gz
tar -czf "$OUT" -C "$WORK" Mote
sha256sum "$OUT"
