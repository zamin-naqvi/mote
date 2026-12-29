# Prepares a runnable Mote bundle in .\Mote: pinned, checksum-verified runtimes and the built-in Whisper model.
#   .\setup.ps1             runtimes + Whisper + Qwen 2.5 0.5B starter model + release build
#   .\setup.ps1 -NoModel    skip the chat model (release bundles never include one)
#   .\setup.ps1 -NoBuild    skip cargo build
param([switch]$NoModel, [switch]$NoBuild)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# Native tools write progress to stderr; only their exit code decides failure.
function Invoke-Native([string]$exe) {
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { & $exe @args } finally { $ErrorActionPreference = $saved }
    if ($LASTEXITCODE -ne 0) { throw "$exe $args failed with exit code $LASTEXITCODE" }
}
Set-Location (Split-Path $PSScriptRoot)
New-Item -ItemType Directory -Force -Path downloads, Mote/models/whisper, Mote/runtime/whisper | Out-Null

function Get-VerifiedFile($url, $target, $sha) {
    if ((Test-Path $target) -and (Get-FileHash $target).Hash -eq $sha) { return }
    curl.exe -fL --retry 3 --connect-timeout 20 --silent --show-error $url -o "$target.part"
    if ($LASTEXITCODE -ne 0) { throw "Could not download $target" }
    if ((Get-FileHash "$target.part").Hash -ne $sha) { throw "Checksum mismatch for $target" }
    Move-Item -LiteralPath "$target.part" -Destination $target -Force
}

# llama.cpp with the Vulkan backend: runs on any modern GPU and falls back to the best CPU build.
$llama = 'b13718'
$zip = "downloads/llama-$llama-vulkan.zip"
Get-VerifiedFile "https://github.com/ggml-org/llama.cpp/releases/download/$llama/llama-$llama-bin-win-vulkan-x64.zip" $zip '5D23E70DFC05201518B05EC7D5B3F475C8A068FEBF9FAF86E79D6D717597F5AF'
Expand-Archive -LiteralPath $zip -DestinationPath "downloads/llama-$llama" -Force
Get-ChildItem "downloads/llama-$llama" -File |
    Where-Object { $_.Name -match '^(ggml.*\.dll|llama\.dll|llama-common\.dll|llama-(server|quantize)(-impl)?\.(exe|dll)|mtmd\.dll|libomp\.dll|LICENSE.*)$' -and $_.Name -ne 'ggml-rpc.dll' } |
    Copy-Item -Destination Mote/runtime
Get-VerifiedFile "https://raw.githubusercontent.com/ggml-org/llama.cpp/$llama/LICENSE" 'Mote/runtime/LICENSE-llama.cpp.txt' '94F29BBED6A22C35B992C5C6EBF0E7C92F13B836B90F36F461C9CF2F0F1D010D'

# whisper.cpp for offline voice input.
$whisper = 'b5907'
$wzip = "downloads/whisper-$whisper-x64.zip"
Get-VerifiedFile "https://github.com/ggml-org/whisper.cpp/releases/download/$whisper/whisper-bin-x64.zip" $wzip 'ECCA07B277D943E9B9F4712856A144B857271A6B333104E511E1988E80DB582B'
Expand-Archive -LiteralPath $wzip -DestinationPath "downloads/whisper-$whisper" -Force
Get-ChildItem "downloads/whisper-$whisper" -Recurse -File |
    Where-Object { $_.Name -match '^(ggml.*\.dll|whisper\.dll|whisper-cli\.exe)$' } |
    Copy-Item -Destination Mote/runtime/whisper
curl.exe -fsSL --retry 3 "https://raw.githubusercontent.com/ggml-org/whisper.cpp/$whisper/LICENSE" -o Mote/runtime/whisper/LICENSE-whisper.cpp.txt
if ($LASTEXITCODE -ne 0) { throw 'Could not fetch the whisper.cpp license' }

# stable-diffusion.cpp for Image studio: a Vulkan build and a CPU fallback.
New-Item -ItemType Directory -Force -Path Mote/runtime/sd, Mote/runtime/sd-cpu, Mote/runtime/tts | Out-Null
$sdBuilds = @(
    @('master-1305-c023fca', 'sd-master-c023fca-bin-win-vulkan-x64.zip', '73F6EE64096CCBB95E9CA41A5C654A52DD608047362280436771DCE364B2ACAB', 'sd'),
    @('master-1307-0a45f1e', 'sd-master-0a45f1e-bin-win-cpu-x64.zip', 'C607A9BFF99C0C654561E666A26D95D266E559FCA16B997B6EAE28B244C137D8', 'sd-cpu')
)
foreach ($b in $sdBuilds) {
    $z = "downloads/$($b[1])"
    Get-VerifiedFile "https://github.com/leejet/stable-diffusion.cpp/releases/download/$($b[0])/$($b[1])" $z $b[2]
    Expand-Archive -LiteralPath $z -DestinationPath "downloads/$($b[3])-x" -Force
    Get-ChildItem "downloads/$($b[3])-x" -File | Where-Object Name -ne 'sd-server.exe' | Copy-Item -Destination "Mote/runtime/$($b[3])"
}

# sherpa-onnx for Voice studio.
$sherpa = 'downloads/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release.tar.bz2'
Get-VerifiedFile 'https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release.tar.bz2' $sherpa '5A1AD01F99CC4CCB4DFD2078D55BD96A3B22B369E9C55D293202F5851919A84A'
New-Item -ItemType Directory -Force downloads/sherpa-x | Out-Null
tar -xjf $sherpa -C downloads/sherpa-x
$bin = 'downloads/sherpa-x/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release/bin'
Copy-Item "$bin/sherpa-onnx-offline-tts.exe", "$bin/onnxruntime.dll", "$bin/onnxruntime_providers_shared.dll" Mote/runtime/tts
curl.exe -fsSL --retry 3 'https://raw.githubusercontent.com/k2-fsa/sherpa-onnx/v2.0.4/LICENSE' -o Mote/runtime/tts/LICENSE-sherpa-onnx.txt

# Built-in multilingual Whisper base model (5-bit, 57 MB).
$hf = 'https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1'
Get-VerifiedFile "$hf/ggml-base-q5_1.bin" 'Mote/models/whisper/ggml-base-q5_1.bin' '422F1AE452ADE6F30A004D7E5C6A43195E4433BC370BF23FAC9CC591F01A8898'

if (!$NoModel) {
    $repo = 'https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/9217f5db79a29953eb74d5343926648285ec7e67'
    $file = 'qwen2.5-0.5b-instruct-q4_k_m.gguf'
    Get-VerifiedFile "$repo/$file" "Mote/models/$file" '74a4da8c9fdbcd15bd1f6d01d621410d31c6fc00986f5eb687824e7b93d7a9db'
    curl.exe -fsSL --retry 3 "$repo/LICENSE" -o Mote/models/Qwen-LICENSE.txt
    if ($LASTEXITCODE -ne 0) { throw 'Could not fetch Qwen license' }
}
if (!$NoBuild) {
    Invoke-Native cargo build --release --locked
    Copy-Item target/release/mote.exe Mote/Mote.exe -Force
    Get-ChildItem target/release/build/webview2* -Filter 'WebView2Loader.dll' -Recurse | Where-Object DirectoryName -like '*\x64' | Select-Object -First 1 | Copy-Item -Destination Mote
}
