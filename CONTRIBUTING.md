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

The [native workflow](.github/workflows/native.yml) runs on pushes to main and version development branches, pull requests and manual dispatch. [GitHub Actions](https://github.com/DavidRDudas/Axiom/actions/workflows/native.yml) exercises Linux, macOS and Windows with stable Rust. The Windows runner also compiles and tests Studio. GPU checks require a desktop with a compatible adapter. See [measurements](BENCHMARKS.md).

Keep a change focused and include a regression test. Preserve deterministic order, source-level edits, explicit work limits and machine-readable diagnostics. Document approximations and their failure cases. Compare scene cache changes with fresh evaluation, undo and rejected edits. Use a fresh output directory under target. Share measurements with the input, units and comparison method.

## Windows desktop

Build the workspace first. In PowerShell run `.\studio\build.ps1` to compile the unsigned x64 app with the Windows .NET Framework compiler and create an archive. Test the interface separately with a fresh path.

```powershell
.\studio\build.ps1 -Test -Output target/StudioChecks
& '.\target\StudioChecks\Axiom Studio.exe'
```

Keep the engine and desktop version in sync. When updating dependencies, fetch them, review license and source availability and regenerate the Windows dependency inventory with `node tools/notices.mjs`.

For a focused guide and preview test, pass `--editing` to a fresh Studio test build. Use `--sketch` for base profiles and repair, and `--features` for face picking, extrusion history, fillets, chamfers, constraints and export checks. Use `--advanced` for inclined supports, constraint solving and selected boundary tools. Run `studio/tests/verify-angled.py` in Blender on its checks folder as shown in [verification history](BENCHMARKS.md). Use `--curves` for connected blends, variable radii, curved sketches and diagnostics. Run `studio/tests/verify-curves.py` against the resulting checks directory. Use `--rims` and [the Blender rim checks](studio/tests/verify-rims.py) for variable runs, tapered branches and inside turns. Use `--surfaces` for the swept rail, flange, window housing, contour wheel and spiral fin. Run [the Blender section measurements](studio/tests/verify-surfaces.py) and [wheel continuity checks](studio/tests/verify-patches.py) on that checks directory. All Studio test groups run in the full suite.

Run `python studio/tests/verify-patches.py --stl target/StudioChecks/checks/wheel.stl` with Python 3.9 or newer for edge checks without Blender. Use `python studio/tests/verify-spiral.py target/StudioChecks/checks/spiral.stl` for the [twisted loft](BENCHMARKS.md#spiral-fin). The [full measurement instructions](BENCHMARKS.md#contour-wheel) include Blender ray probes and [offline slicer tests](studio/tests/slice-check.mjs). Use fresh directories and keep test G-code off printers.

Build the release MSI and portable ZIP together using PowerShell 7, the full CLI and the official [WiX 3.14.1 binaries](https://github.com/wixtoolset/wix3/releases/tag/wix3141rtm). Save `wix314-binaries.zip` under `target`. The packaging script verifies its SHA-256 before extracting it. WiX is an MS-RL build tool and is not installed alongside Studio.

```powershell
./studio/package.ps1 -WixArchive target/wix314-binaries.zip -Output target/StudioRelease
```

Use a fresh output directory. Distribute only the MSI, ZIP and SHA256SUMS.txt. The unsigned release installs under the current user's local application data folder, adds a Start menu shortcut and checks for .NET Framework 4.8. Remove an existing build of the same numeric version before installing a replacement. The stable MSI has separate identifiers from the development preview. The [installation test](studio/tests/installer.ps1) is reserved for disposable Windows runners. It compares installed files with the ZIP, checks the shortcut, exercises the installed executable and uninstalls the application it just installed. A second pass uses the published v0.2.0 MSI with its SHA-256 pinned. A preview must leave that installation intact. A newer stable build must replace it. Both cases check a project copied outside the installation.

Numbered release candidates use Preview. On the disposable runner, `-BuildUpgradeTest` also builds a stable-channel test MSI under `build/` with that same candidate payload. The test upgrades v0.2.0, verifies files, registration and the shortcut, edits the saved project and uninstalls. Keep the test MSI off user machines and out of releases. Only the top-level distribution MSI, portable ZIP and checksum file are release assets.

The [guide driver](studio/tests/InstalledGuide.cs) runs the shipping WPF entry point with the application directory as its base. It operates the actual property, cut, inspection and history controls. The test binary is separate from Studio. To test an extracted release directly, use a fresh output name.

```powershell
./studio/tests/installed-guide.ps1 -Studio 'target/StudioRelease/AxiomStudio-v0.3.0-rc.1-windows-x64/Axiom Studio.exe' -Output target/GuideTest.exe
```

## README animation

With Python 3 and Pillow installed, run the following from the repository root. On Windows append `.exe` to the engine path.

```sh
python tools/demo.py target/release/axiom target/lamp-frames
```

Each frame uses the real constraint solver and CPU path tracer with seed 27, 12 samples and denoising. The 21 poses follow a cosine ramp. The GIF reverses the sequence for a 40-frame loop. This is a parameter animation, not a rigid-body simulation.

## Pull requests

Explain the use case, checks performed and any remaining uncertainty. Include only material you can contribute under the project license. Retain credits and document separate terms for any proposed third-party inputs.
