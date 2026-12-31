Private AI that runs entirely on your PC, now for **Windows and Linux**.

### Download
- **Windows 10/11:** `Mote-Setup-0.5.1-x64.exe` (installer, no admin rights needed) or the portable zip.
- **Linux x86-64:** `Mote-0.4.1-linux-x64.tar.gz (from the 0.4.1 release)`. Unpack it, then run `./install.sh` to add Mote to your app menu, or run `./mote` directly. It needs WebKitGTK 4.1 and GTK 3, which most desktops already have (Ubuntu 24.04+, Debian 13, Fedora 40+). On Ubuntu: `sudo apt install libwebkit2gtk-4.1-0`.

No chat model is included. Open **Model library** to download one, or drag in a `.gguf` file.

### New in 0.5.1
- **Speech training.** A new Speech tab in Training makes a small speech model that knows your voice:
  - Record clips with your microphone, or add audio and video files. Long files are split into clips of up to 30 seconds at pauses.
  - Draft transcripts with Whisper on your PC, then correct them.
  - Fine-tune Whisper Tiny (75 MB) or Base (148 MB). Mote tests clips it did not train on before and after, and shows the word error rate. In our test with invented names it fell from 25% to 2.3%.
  - The trained model is saved for whisper.cpp and can be used for voice input with one click.
  - One-time setup: about 200 MB on top of the YOLO tools (Transformers and Whisper Tiny).
- Fixed: Mote now finds its Python tools after the data folder is moved.

### New in 0.5.0
- **Training.** A new page to teach models with your own data, all on your PC:
  - Text datasets with labels, import from CSV/JSONL/JSON or from your chats, export to JSONL or CSV, and auto-labelling with a local model.
  - **Use in chats** teaches any model instantly with your closest examples.
  - **Fine-tune** small chat models with llama.cpp and save the result as a new 8-bit model.
  - **Images & video:** draw boxes on photos and video frames, auto-label with YOLOv8n or your own model, train YOLO on the CPU, and export it as PyTorch, ONNX or TorchScript. The YOLO tools are a one-time 1 GB download (Ultralytics, AGPL-3.0) and then work offline.
- Fine-tuning and YOLO training are available on Windows in this release.

### New in 0.4.1
- **Linux release** with the same features: chat, vision, voice input, Image studio and Voice studio. GPU acceleration uses Vulkan and falls back to the CPU.
- **Faster startup.** The window opens about twice as fast: the math renderer now loads only when a reply contains math, the window opens in your theme's color with no white flash, and the model loads after the window appears.
- **Faster prompts.** Mote now picks the fastest KV cache setting for your context size, uses bigger prompt batches, and keeps a prompt cache in memory. On an Intel Iris Xe laptop, prompts read about 25% faster, and retrying or going back to a chat takes about a third of the time.
- **New model picker.** Search, separate sections for chat and vision models, clear names, badges for Vision, Uncensored, Loaded and CPU-only models, and the speed each model actually reached on your PC.
