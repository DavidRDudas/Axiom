# Contributing to Axiom

Try [a small model](examples/table.ax) before making a change. A good issue includes the smallest source program you can share, your platform, the output of `axiom --version`, the exact invocation, and expected and actual behavior. Include a seed and camera settings for rendering issues. Remove local paths and sensitive inputs.

## Development

Install stable Rust, then run the following commands from the repository root. On Windows GNU put the target's MinGW tools on PATH. The PowerShell helper also recognizes an existing `target/build-tools/ucrt64/bin` installation.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --all-targets
cargo test --locked --workspace --all-targets --release
cargo build --locked --release --workspace --bins --examples
```

The [CI template](docs/ci.yml) contains repeatable headless commands for Linux, macOS and Windows. The alpha was tested locally on Windows GNU. A desktop with a compatible adapter is needed to run GPU checks manually. See [measurements](BENCHMARKS.md).

Keep a change focused and include a regression test. Preserve deterministic order, source-level edits, explicit work limits and machine-readable diagnostics. Document approximations and their failure cases. Compare scene cache changes with fresh evaluation, undo and rejected edits. Use a fresh output directory under target. Share measurements with the input, units and comparison method.

## Windows desktop

Build the workspace first. In PowerShell run `.\studio\build.ps1` to compile the unsigned x64 app with the Windows .NET Framework compiler and create an archive. Test the interface separately with a fresh path.

```powershell
.\studio\build.ps1 -Test -Output target/StudioChecks
& '.\target\StudioChecks\Axiom Studio.exe'
```

Keep the engine and desktop version in sync. When updating dependencies, fetch them, review license and source availability and regenerate the Windows dependency inventory with `node tools/notices.mjs`.

## README animation

With Python 3 and Pillow installed, run the following from the repository root. On Windows append `.exe` to the engine path.

```sh
python tools/demo.py target/release/axiom target/lamp-frames
```

Each frame uses the real constraint solver and CPU path tracer with seed 27, 12 samples and denoising. The 21 poses follow a cosine ramp. The GIF reverses the sequence for a 40-frame loop. This is a parameter animation, not a rigid-body simulation.

## Pull requests

Explain the use case, checks performed and any remaining uncertainty. Include only material you can contribute under the project license. Retain credits and document separate terms for any proposed third-party inputs.
