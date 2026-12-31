# Builds the installer and portable zip into .\dist. Chat models are never bundled.
#   .\release.ps1              build dist\Mote-Setup-<version>-x64.exe and dist\Mote-<version>-portable-x64.zip
#   .\release.ps1 -Publish     also tag v<version> and upload both files to a GitHub release (needs gh)
param([switch]$Publish)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# Native tools write progress to stderr; only their exit code decides failure.
function Invoke-Native([string]$exe) {
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { & $exe @args } finally { $ErrorActionPreference = $saved }
    if ($LASTEXITCODE -ne 0) { throw "$exe $args failed with exit code $LASTEXITCODE" }
}
Set-Location (Split-Path $PSScriptRoot)
$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value

& "$PSScriptRoot\setup.ps1" -NoModel
# Training needs llama-finetune, which llama.cpp does not ship prebuilt.
if (!(Test-Path Mote/runtime/llama-finetune.exe)) { & "$PSScriptRoot\build-finetune.ps1" }
Invoke-Native cargo test --release --locked

$stage = 'dist/stage'
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force "$stage/models/whisper" | Out-Null
Copy-Item Mote/Mote.exe, Mote/WebView2Loader.dll, LICENSE.md, README.md, PRIVACY.md, TERMS.md, THIRD_PARTY_NOTICES.md, ui/vendor/LICENSE-katex.txt $stage
Copy-Item Mote/runtime $stage -Recurse
Copy-Item Mote/models/whisper/ggml-base-q5_1.bin "$stage/models/whisper/"
Set-Content "$stage/models/README.txt" "Put GGUF chat models here, or download them from Model library in Mote.`r`nPut extra Whisper models (ggml-*.bin) in the whisper folder."

$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (!$iscc) { throw 'Inno Setup 6 not found. Install it with: winget install JRSoftware.InnoSetup' }
Invoke-Native $iscc /Q "/DAppVersion=$version" "/DStage=$PWD\dist\stage" scripts\installer\mote.iss

$setup = "dist/Mote-Setup-$version-x64.exe"
$portable = "dist/Mote-$version-portable-x64.zip"
if (Test-Path $portable) { Remove-Item $portable }
Compress-Archive -Path "$stage/*" -DestinationPath $portable -CompressionLevel Optimal
Get-Item $setup, $portable | ForEach-Object { '{0}  {1:N1} MB  {2}' -f $_.Name, ($_.Length / 1MB), (Get-FileHash $_.FullName).Hash }

if ($Publish) {
    $tag = "v$version"
    $notes = Get-Content -Raw "scripts/installer/notes.md" -ErrorAction SilentlyContinue
    if (!$notes) { $notes = "Mote $version" }
    Set-Content dist/notes.md $notes
    Invoke-Native gh release create $tag $setup $portable --title "Mote $version" --notes-file dist/notes.md
}
