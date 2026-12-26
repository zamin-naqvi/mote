Private AI for Windows that runs entirely on your PC.

**Download `Mote-Setup-0.4.0-x64.exe`** below and run it. It installs for your user account, without admin rights. The portable zip runs without installing.

No chat model is included. Open **Model library** to download one, or drag a `.gguf` file onto the window.

### New in 0.4.0
- **Big models no longer fail to load.** If a model does not fit in GPU memory, Mote moves it to the CPU. If that fails, it lowers the context size, then retries with the safest settings. It remembers what worked for each model. Errors now say why a model failed, instead of "Model stopped".
- **Image understanding.** Attach, paste or drop images into chat. Vision projectors (mmproj) are paired automatically.
- **Image studio.** Text to image with SD-Turbo, Z-Image Turbo, FLUX.1 schnell or Stable Diffusion 1.5, with style presets and seeds. You can also start from a reference image to edit or restyle it.
- **Voice studio.** Natural text to speech with Kokoro (24 voices), with a waveform player.
- **Model library tabs** for Chat, Vision, Image and Voice, with curated, checksum-verified packs labelled with how well each runs on your PC.
- **Model pickers** in the top bar and the chat bar.
- **Custom dropdowns, sliders, scrollbars and audio player**, plus the Urbanist font for titles.
- **Legal:** first-run agreement, Privacy policy, Terms of use and Third-party notices in Settings and in the repository.
- "Thinking off" now really turns off thinking for models that always reason.
- Removed the experimental Agent and Wingsuit modes.
