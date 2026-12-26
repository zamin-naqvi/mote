# Contributing to Mote

Thanks for helping make Mote better. Bug reports, ideas and pull requests are all welcome.

## Reporting bugs and ideas

- Use the [issue forms](https://github.com/zamin-naqvi/mote/issues/new/choose). Include your Mote version, Windows version, CPU, GPU, RAM and the exact model file name.
- Never paste private chats, files or personal data into an issue.
- Report security problems privately, as described in [SECURITY.md](SECURITY.md).

## Building

Requires Rust (stable, MSVC) on Windows 10 or 11.

```powershell
.\scripts\setup.ps1      # pinned, checksum-verified runtimes and a small starter model
.\Mote\Mote.exe          # run the app
cargo test --release     # unit tests
```

End-to-end tests that need real models are marked `#[ignore]`; see the test names in `src/` and the environment variables they read.

## Project layout

| Path | What it is |
| --- | --- |
| `src/` | Rust desktop shell: window, model server, downloads, voice, image and speech runtimes |
| `ui/` | The interface: HTML, CSS and JavaScript, compiled into the exe |
| `scripts/` | Setup, release and installer scripts |
| `docs/` | Screenshots, GIF and charts used by the README |

## Pull requests

- Keep changes focused, and explain what changed and why.
- Mote is offline first: do not add network calls, analytics or telemetry. Downloads must stay opt-in, HTTPS only and checksum-verified.
- Match the existing style. Run `cargo test --release` before you open the PR.
- By contributing, you agree that your contribution is licensed under the [MIT License](LICENSE.md) and that you follow the [Code of conduct](CODE_OF_CONDUCT.md).
