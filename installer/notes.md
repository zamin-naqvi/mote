Private, offline AI chat for Windows.

**Download `Mote-Setup-0.3.0-x64.exe`** and run it. It installs for your user account and does not need admin rights. The portable zip runs without installing.

No chat model is included. Drag a `.gguf` file onto the window, or turn off Offline mode in Settings > Privacy to download one from the Model library.

### New in 0.3.0
- GPU acceleration on NVIDIA, AMD and Intel graphics through Vulkan. Replies stream 2-3x faster than 0.2 on an Intel Iris Xe laptop (about 55-75 tokens/s with Qwen 2.5 0.5B).
- Large models fit automatically: layers that do not fit on the GPU stay in RAM, and models larger than RAM stream from disk.
- Context windows up to 256K tokens with an 8-bit or 4-bit KV cache.
- N-gram speculative decoding for faster code edits.
- Voice input with a built-in offline Whisper model, voice commands, and a glowing listening animation. Press Ctrl+M or tap the mic.
- General, Code, Study and Write modes.
- Markdown replies with tables and syntax-colored code blocks that you can copy.
- A collapsible thinking block for reasoning models.
- Edit and resend your last message, export chats to Markdown, and attach code files up to 1 MB.
- Offline mode is on by default. Mote does not touch the internet unless you turn it off to download models.
