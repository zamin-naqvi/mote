# Third-Party Notices

Mote bundles or downloads the following open-source software and models. Each is the property of its authors and is used under its license. License files ship in the `runtime` folders of the install.

## Bundled software

| Component | Use in Mote | License |
| --- | --- | --- |
| [llama.cpp](https://github.com/ggml-org/llama.cpp) (ggml) | Chat and vision models | MIT |
| [whisper.cpp](https://github.com/ggml-org/whisper.cpp) | Voice input | MIT |
| [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp) | Image studio | MIT |
| [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) | Voice studio | Apache 2.0 |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) | Used by sherpa-onnx | MIT |
| [KaTeX](https://katex.org) | Math in replies | MIT |
| [Urbanist](https://github.com/coreyhu/Urbanist) font | App title and headings | SIL Open Font License 1.1 |
| LLVM OpenMP | Used by llama.cpp | Apache 2.0 with LLVM exception |
| llama.cpp `llama-finetune` and `llama-quantize` | Fine-tuning in Training | MIT |
| [tao](https://github.com/tauri-apps/tao), [wry](https://github.com/tauri-apps/wry), [cpal](https://github.com/RustAudio/cpal) and other Rust crates | Desktop shell, web view, audio | MIT / Apache 2.0 |
| New chat button design from [Uiverse.io by Spacious74](https://uiverse.io/Spacious74/helpless-tiger-55) | Sidebar button | MIT |

## Downloaded on request

Pressing **Set up** for YOLO in Training downloads these into Mote's data folder. They are not part of Mote's installer.

| Component | Use in Mote | License |
| --- | --- | --- |
| [Ultralytics YOLO](https://github.com/ultralytics/ultralytics) and YOLOv8n weights | Image labelling, training and export | AGPL-3.0 (commercial licenses from Ultralytics) |
| [PyTorch](https://pytorch.org) (CPU) and torchvision | Used by YOLO | BSD-3-Clause |
| [uv](https://github.com/astral-sh/uv) and a [python-build-standalone](https://github.com/astral-sh/python-build-standalone) Python 3.12 | Installs and runs YOLO | MIT / Apache 2.0, PSF |
| ONNX, onnxslim, ONNX Runtime | ONNX export | Apache 2.0 / MIT |
| [Hugging Face Transformers](https://github.com/huggingface/transformers) and huggingface_hub | Speech training | Apache 2.0 |
| OpenAI Whisper Tiny and Base weights | Speech training base models | MIT |
| Whisper to ggml conversion, adapted from whisper.cpp's `convert-h5-to-ggml.py` | Saving trained speech models | MIT |

Models you train with YOLO are subject to the AGPL-3.0 terms of Ultralytics unless you have a commercial license from Ultralytics.

## Bundled model

| Model | Use | License |
| --- | --- | --- |
| OpenAI Whisper base (ggml q5_1) | Voice input | MIT |

## Models you can download

Models in the Model library come from third parties and keep their own licenses, for example Qwen (Apache 2.0 / Qwen license), Gemma (Gemma Terms of Use), FLUX.1 schnell (Apache 2.0), Z-Image (Apache 2.0), Stable Diffusion 1.5 and SD-Turbo (CreativeML OpenRAIL-M / Stability AI community license) and Kokoro (Apache 2.0). Check the model page before using a model, especially for commercial use.
