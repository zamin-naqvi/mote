Private AI that runs entirely on your PC, now for **Windows and Linux**.

### Download
- **Windows 10/11:** `Mote-Setup-0.4.1-x64.exe` (installer, no admin rights needed) or the portable zip.
- **Linux x86-64:** `Mote-0.4.1-linux-x64.tar.gz`. Unpack it, then run `./install.sh` to add Mote to your app menu, or run `./mote` directly. It needs WebKitGTK 4.1 and GTK 3, which most desktops already have (Ubuntu 24.04+, Debian 13, Fedora 40+). On Ubuntu: `sudo apt install libwebkit2gtk-4.1-0`.

No chat model is included. Open **Model library** to download one, or drag in a `.gguf` file.

### New in 0.4.1
- **Linux release** with the same features: chat, vision, voice input, Image studio and Voice studio. GPU acceleration uses Vulkan and falls back to the CPU.
- **Faster startup.** The window opens about twice as fast: the math renderer now loads only when a reply contains math, the window opens in your theme's color with no white flash, and the model loads after the window appears.
- **Faster prompts.** Mote now picks the fastest KV cache setting for your context size, uses bigger prompt batches, and keeps a prompt cache in memory. On an Intel Iris Xe laptop, prompts read about 25% faster, and retrying or going back to a chat takes about a third of the time.
- **New model picker.** Search, separate sections for chat and vision models, clear names, badges for Vision, Uncensored, Loaded and CPU-only models, and the speed each model actually reached on your PC.
