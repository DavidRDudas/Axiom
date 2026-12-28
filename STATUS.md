# Release status

## v0.2.0-dev.1 · Studio preview

The development branch adds the guided [bearing mount](examples/mount.ax), parameter and finish previews, dimension callouts, cursor-centered zoom and a per-user Windows installer. The published [alpha](https://github.com/DavidRDudas/Axiom/releases/tag/v0.1.0-alpha) remains unchanged.

On Windows GNU, formatting, Clippy, 478 Rust tests per profile and 578 offscreen Studio checks passed. The MSI and portable ZIP each yielded the same 79 application files. The extracted engine solved the edited mount, and the portable export matched the independent reader. The local test used administrative extraction without registering an application on the developer's computer.

[Native CI](https://github.com/DavidRDudas/Axiom/actions/workflows/native.yml) is enabled. The [main baseline](https://github.com/DavidRDudas/Axiom/actions/runs/52358969593) passed on Linux, macOS and Windows. Check the workflow for each development commit separately. Studio remains Windows-only and unsigned. Test a clean install, Start menu launch and uninstall before wider distribution. The preview tests do not establish physical safety or validate the experimental engineering forecasts.

Next, have a first-time user edit the mount and reopen the saved file on a clean Windows desktop, then address failures in that workflow before tagging a release.

## v0.1.0-alpha · 2026-12-28

This is the first open-source release candidate for Axiom. The [README](README.md) contains the Windows and source workflows. All fifteen Rust crates and the desktop shell carry the alpha version. The original code is [MIT licensed](LICENSE). Third-party assets and dependencies retain their own terms.

The selected source tree passed the [local Windows checks](BENCHMARKS.md) in both build profiles. The release includes the modeler, MCP interface, renderer, procedural assets, motion tools and experimental inverse and mechanical features. The package is unsigned. The unversioned local experiment archive, credentials, downloaded raw datasets and historical builds are excluded. Tests retain their necessary fixtures.

Hosted CI and cross-platform release packages remain unverified. The controller-dependent rotor study missed the interior maxima on separate runs. [Known limitations](KNOWN_LIMITATIONS.md) apply.

Next, reproduce the public checkout and first model on other machines, prioritize reports of broken modeling workflows and gather synchronized repeat measurements under controlled loads for the experimental solver. See the [roadmap](ROADMAP.md).
