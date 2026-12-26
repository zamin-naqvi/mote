Private, offline AI chat for Windows.

**Download `Mote-Setup-0.3.1-x64.exe`** and run it. It installs for your user account and does not need admin rights. The portable zip runs without installing.

No chat model is included. Drag a `.gguf` file onto the window, or turn off Offline mode in Settings > Privacy to download one from the Model library.

### New in 0.3.1
- Rich Markdown: nested lists, task lists, aligned tables, callouts (`> [!TIP]`), highlights, keyboard keys, links, and math rendered offline with KaTeX.
- Better code blocks: syntax colors for 30+ languages, diffs, line numbers, a wrap toggle, Copy, and Save to file.
- Smoother streaming: text flows at a steady 60 fps, and only the last paragraph re-renders while the reply is written.
- Instant first reply: the model loads when Mote opens or when you start typing. Turn this off in Settings > Inference.
- The chat bar gradient is back, and the voice glow now uses GPU-only animation. The ripple rings around the mic button are gone.

### Included from 0.3.0
- GPU acceleration on NVIDIA, AMD and Intel graphics through Vulkan, about 2-3x faster than 0.2.
- Large models fit automatically across GPU, RAM and disk. Context windows up to 256K tokens.
- Offline voice input with a built-in Whisper model and voice commands (Ctrl+M).
- General, Code, Study and Write modes. Offline mode is on by default.
