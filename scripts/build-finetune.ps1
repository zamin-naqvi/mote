# Builds llama.cpp's finetune tool (CPU, static) for Mote's Training page and copies it to Mote/runtime.
# Needs CMake and a MinGW-w64 toolchain on PATH (for example: winget install BrechtSanders.WinLibs.POSIX.UCRT).
param([string]$Tag = 'b13718')
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
New-Item -ItemType Directory downloads -Force | Out-Null
$tar = "downloads/llama-src-$Tag.tar.gz"
if (-not (Test-Path $tar)) { curl.exe -fL -sS -o $tar "https://github.com/ggml-org/llama.cpp/archive/refs/tags/$Tag.tar.gz" }
$src = "downloads/llama-src/llama.cpp-$Tag"
if (-not (Test-Path $src)) { New-Item -ItemType Directory downloads/llama-src -Force | Out-Null; tar -xzf $tar -C downloads/llama-src }
# Chat templates use special tokens (<|im_start|> ...); tokenize them as tokens, not plain text.
$cpp = "$src/examples/training/finetune.cpp"
$t = [IO.File]::ReadAllText($cpp)
$t = $t.Replace('common_tokenize(ctx, params.prompt, true)', 'common_tokenize(ctx, params.prompt, true, true)')
[IO.File]::WriteAllText($cpp, $t)
$flags = '-D_WIN32_WINNT=0x0A00'
cmake -S $src -B "$src/build" -G "MinGW Makefiles" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DGGML_NATIVE=OFF -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_OPENMP=OFF `
  -DLLAMA_CURL=OFF -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_SERVER=OFF "-DCMAKE_EXE_LINKER_FLAGS=-static" "-DCMAKE_CXX_FLAGS=$flags" "-DCMAKE_C_FLAGS=$flags"
cmake --build "$src/build" --target llama-finetune -j 8
Copy-Item "$src/build/bin/llama-finetune.exe" Mote/runtime/ -Force
Write-Host "llama-finetune.exe copied to Mote/runtime"
