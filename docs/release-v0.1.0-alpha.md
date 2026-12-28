# Axiom v0.1.0-alpha

A first public preview of Axiom, a programmable 3D modeling engine in Rust. One editable source file works in Studio, the CLI and a local MCP session.

## Try the Windows build

1. Download **AxiomStudio-v0.1.0-alpha-windows-x64.zip** and extract the whole folder.
2. Run **Axiom Studio.exe**. Keep the adjacent CLI and Examples folder in place. This unsigned x64 build requires .NET Framework 4.8.
3. Start with the carriage or open the Atelier example. Change a dimension, inspect the solved parts and render or export the result.

The release includes editable assemblies, Boolean geometry, CPU path tracing, GPU preview, GLB and OBJ output, procedural models and motion experiments. Source builds require stable Rust. The CLI works offline after building.

## Verification and scope

The staged tree passed 477 Rust tests in each of debug and release, and 550 local desktop checks. The alpha's APIs and formats can change. Reconstruction and physical prediction are experimental. Use independent validation before fabrication or operation.

The checksums file covers the packaged Windows ZIP. For example, in PowerShell run `Get-FileHash .\AxiomStudio-v0.1.0-alpha-windows-x64.zip` and compare its SHA-256 value.

Original code is MIT licensed. Dependency notices and data credits are included in the package.
