# Release status

## v0.1.0-alpha · 2026-12-28

This is the first open-source release candidate for Axiom. The [README](README.md) contains the Windows and source workflows. All fifteen Rust crates and the desktop shell carry the alpha version. The original code is [MIT licensed](LICENSE). Third-party assets and dependencies retain their own terms.

The selected source tree passed the [local Windows checks](BENCHMARKS.md) in both build profiles. The release includes the modeler, MCP interface, renderer, procedural assets, motion tools and experimental inverse and mechanical features. The package is unsigned. The unversioned local experiment archive, credentials, downloaded raw datasets and historical builds are excluded. Tests retain their necessary fixtures.

Hosted CI and cross-platform release packages remain unverified. The controller-dependent rotor study missed the interior maxima on separate runs. [Known limitations](KNOWN_LIMITATIONS.md) apply.

Next, reproduce the public checkout and first model on other machines, prioritize reports of broken modeling workflows and gather synchronized repeat measurements under controlled loads for the experimental solver. See the [roadmap](ROADMAP.md).
