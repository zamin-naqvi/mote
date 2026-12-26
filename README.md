# Mote

A private AI chat app for Windows that runs entirely on your PC. Code, study and write with local models, talk to it with your voice, and never send a word to the internet.

- **Offline by default.** Chats, voice and models run on this PC. Mote does not connect to the internet unless you turn off Offline mode to download a model.
- **Fast.** GPU acceleration through Vulkan works on NVIDIA, AMD and Intel graphics, including laptop iGPUs. N-gram speculative decoding speeds up code edits and repeated text.
- **Big models on normal PCs.** Layers that do not fit on the GPU stay in RAM automatically, mixture-of-experts models keep their experts in RAM, and models larger than RAM stream from disk.
- **Long context.** Up to 256K tokens, with an 8-bit or 4-bit KV cache that fits 2-4x more context in the same memory.
- **Voice input.** Tap the mic (or press Ctrl+M), speak, and the built-in Whisper model transcribes on your PC. Voice commands such as "new chat", "send", "stop" and "try again" work too.
- **Modes for real work.** General, Code, Study (a patient tutor) and Write, each with its own instructions.
- **Rich answers.** Full Markdown with nested and task lists, aligned tables, callouts, math rendered by KaTeX ($x^2$ and $$...$$), and code blocks with syntax colors, line numbers, wrap, copy and save to file. Replies stream smoothly at 60 fps. Reasoning models show their thinking in a collapsible block.
- **Instant first reply.** The model loads when Mote opens or when you start typing, so the answer starts right away.
- **Your files.** Attach source code or text files up to 1 MB, edit and resend your last message, and export any chat to Markdown.

## Install

Download `Mote-Setup-<version>-x64.exe` from [Releases](https://github.com/zamin-naqvi/mote/releases) and run it. It installs for your user account only, so it does not need admin rights. A portable zip is also available.

Mote does not include a chat model. Get one of these ways:

1. Drag a `.gguf` file onto the window, or use **Model library > Open GGUF**.
2. Turn off Offline mode (Settings > Privacy) and download one from **Model library**. Turn Offline mode back on afterwards.

### Which model?

| Your PC | Try |
| --- | --- |
| 8 GB RAM | Qwen3 1.7B or Llama 3.2 3B, Q4_K_M |
| 16 GB RAM | Qwen3 4B to 8B, Qwen2.5 Coder 7B, Q4_K_M |
| 32 GB RAM | Qwen3 30B A3B (MoE), gpt-oss 20B, Qwen3 14B |
| 64 GB+ or a large GPU | Qwen3 235B A22B, Llama 3.3 70B, Q4 or lower |

Q4_K_M is a good balance of size and quality. Mixture-of-experts models (names with A3B, A22B and similar) run much faster than their size suggests because only part of the model runs for each token.

## Voice

The installer includes the multilingual Whisper base model (57 MB). For better accuracy, put a larger whisper.cpp model such as `ggml-small-q5_1.bin` or `ggml-large-v3-turbo-q5_0.bin` in `models\whisper` beside `Mote.exe`, then choose it in Settings > Voice.

| Say | Does |
| --- | --- |
| new chat | Starts a new chat |
| send | Sends the message |
| stop | Stops the reply |
| clear | Clears the message box |
| try again | Regenerates the last reply |
| copy that | Copies the last reply |
| dark mode / light mode | Switches theme |
| open settings / open models | Opens that page |

Anything else is typed into the message box. Turn on **Send after speaking** to send it right away.

## Privacy

- The model server (llama.cpp) listens only on `127.0.0.1` with a random key, runs with `--offline`, and is closed with the app.
- Voice is recorded into memory, transcribed by whisper.cpp, and the temporary audio file is deleted right away.
- The interface is local HTML with a strict Content Security Policy that blocks all network requests, and its web traffic goes to a dead local proxy.
- Chats are stored in `%LOCALAPPDATA%\Mote`. Temporary chats are never saved.
- Everything works with the network cable unplugged or Wi-Fi off.

Mote draws its window with Microsoft Edge WebView2, which is part of Windows. The WebView2 runtime can send Microsoft its own diagnostic data, according to your Windows privacy settings (Settings > Privacy & security > Diagnostics & feedback). Mote's chats, files and voice are never part of that.

## Build from source

Requires Rust (stable, MSVC) on Windows 10 or 11.

```powershell
.\setup.ps1            # verified llama.cpp + whisper.cpp runtimes, Whisper model, a small starter model, release build
.\Mote\Mote.exe
cargo test --release -- --include-ignored   # includes end-to-end chat and voice tests
.\release.ps1          # installer and portable zip in .\dist (needs Inno Setup 6)
```

## Credits

Mote is built on [llama.cpp](https://github.com/ggml-org/llama.cpp), [whisper.cpp](https://github.com/ggml-org/whisper.cpp), [KaTeX](https://katex.org) (all MIT) and OpenAI Whisper weights (MIT). Mote itself is MIT licensed.
