# Privacy Policy

_Last updated: 26 December 2026_

Mote is a desktop app that runs AI models on your own computer. This policy explains what happens to your data. In short: **your data stays on your PC, and the Mote developers never receive it.**

## What Mote does not do

- Mote has no accounts, no servers and no analytics. The Mote developers do not collect, receive, store, sell or share your chats, files, images, voice, screenshots or usage data.
- Mote does not send your messages, attachments, recordings or images anywhere. All AI processing (chat, vision, voice input, image and voice generation) runs on your computer.

## Data stored on your computer

Mote stores the following only on your PC, in `%LOCALAPPDATA%\Mote` and in the `models` folder next to `Mote.exe`:

- Chat history, including attached files and images. Temporary chats are not saved.
- Settings and your download queue.
- Images and audio you generate (`%LOCALAPPDATA%\Mote\images` and `audio`).
- Training datasets, image datasets, labels and the models you train (`%LOCALAPPDATA%\Mote\datasets`, `vision` and `speech`). Speech datasets keep your recordings as WAV files until you delete them.
- Models you download or open.

Chat history is stored as plain, unencrypted files. Anyone with access to your Windows account can read them. You can delete chats in the app, or delete the folders above at any time. Uninstalling Mote asks whether to keep downloaded models.

## Voice input

When you use the microphone, audio is recorded into memory, transcribed by the bundled Whisper model on your PC, and the temporary audio file is deleted right away. Audio is never uploaded.

## Internet connections

Mote starts in **Offline mode**. While Offline mode is on, Mote's own code does not connect to the internet.

If you turn off Offline mode to browse or download models, Mote connects to:

- **Hugging Face** (`huggingface.co`) to search and download models.
- **GitHub** (`github.com`) to download voice packs from the sherpa-onnx project.
- Only if you press **Set up** for YOLO in Training: **GitHub** (`github.com`) for the uv installer, a Python build and the YOLOv8n weights, **PyPI** (`pypi.org`, `files.pythonhosted.org`) and **PyTorch** (`download.pytorch.org`) for Python packages. Setting up speech training also downloads Transformers from PyPI and the Whisper Tiny or Base model from **Hugging Face** (`huggingface.co`). This happens once. Afterwards YOLO and Whisper training run with its update checks and analytics turned off and with network access blocked.

These services see your IP address and which files you request, like any download, under their own privacy policies. Mote sends nothing else. When a download started from an offline prompt finishes, Mote turns Offline mode back on.

Mote draws its window with **Microsoft Edge WebView2**, a part of Windows. The WebView2 runtime may send diagnostic data to Microsoft according to your Windows privacy settings (Settings > Privacy & security > Diagnostics & feedback). Mote blocks web requests from its interface, and your chats, files and voice are never part of that data.

## Children

Mote is not directed at children under 13. Local AI models can produce content that is not suitable for children.

## Changes

If this policy changes, the new version ships with the app and on GitHub, with a new date at the top.

## Contact

Questions or concerns: open an issue at https://github.com/zamin-naqvi/mote/issues. For security problems, see [SECURITY.md](SECURITY.md).
