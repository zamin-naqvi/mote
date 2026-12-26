# Security Policy

## Supported versions

Security fixes go into the latest release. Please update to the newest version from [Releases](https://github.com/zamin-naqvi/mote/releases) before reporting.

| Version | Supported |
| --- | --- |
| Latest release | Yes |
| Older releases | No |

## Reporting a vulnerability

Please **do not open a public issue** for security problems.

Report privately through GitHub: go to the repository's **Security** tab and choose **Report a vulnerability** (private vulnerability reporting). Include:

- what the problem is and its impact,
- steps to reproduce, and the Mote version and Windows version,
- any proof-of-concept files (do not include personal data).

You can expect an acknowledgement within 7 days. Once a fix is ready, it ships in a new release and the advisory is published with credit to you, unless you prefer to stay anonymous.

## Scope

In scope:

- Mote's own code: the desktop shell, the interface, the downloader, and how Mote starts and talks to its bundled runtimes.
- Ways for a file, model, web content or model output to run code, read files or reach the network without the user's approval.

Out of scope:

- Bugs in bundled third-party projects (llama.cpp, whisper.cpp, stable-diffusion.cpp, sherpa-onnx, KaTeX, WebView2). Please report those upstream; tell us too if Mote should update.
- Harmful or wrong output from AI models.
- Attacks that need an attacker to already control the user's Windows account.

## Security design

- The model server listens only on `127.0.0.1`, uses a random key per launch, runs with `--offline`, and is killed with the app through a Windows job object.
- The interface is local HTML with a strict Content Security Policy, blocks navigation and new windows, and routes web traffic to a dead local proxy.
- Downloads are HTTPS-only, pinned to exact revisions where possible, verified with SHA-256 before use, and written only inside the `models` folder.
- Offline mode is on by default; network features are disabled in the Rust code, not only in the interface.
- Image and voice runtimes only read pack files listed in a validated pack.json inside the models folder.
