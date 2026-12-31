#!/usr/bin/env bash
# Checks a built Mote.app: the UI starts and reports back, and every bundled tool loads.
set -uo pipefail
APP=${1:-target/macos-pkg/Mote.app}
RT=$APP/Contents/Resources/runtime
MOTE_SMOKE=1 perl -e 'alarm 120; exec @ARGV' "$APP/Contents/MacOS/mote" > smoke.log 2>&1
cat smoke.log | tail -5
grep -q 'MOTE_SMOKE {.*"ok":true' smoke.log || { echo "UI smoke test failed"; exit 1; }
fail=0
for b in llama-server llama-quantize llama-finetune whisper/whisper-cli sd/sd-cli tts/sherpa-onnx-offline-tts; do
  out=$(perl -e 'alarm 20; exec @ARGV' "$RT/$b" --help 2>&1); code=$?
  if [ $code -ge 128 ] || echo "$out" | grep -qi 'dyld\|library not loaded\|code signature'; then
    echo "FAIL $b (exit $code)"; echo "$out" | head -5; otool -L "$RT/$b" | head -12; fail=1
  else
    echo "ok   $b (exit $code)"
  fi
done
"$RT/llama-server" --list-devices 2>&1 | tail -3
exit $fail
