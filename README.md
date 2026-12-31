# Axiom

**Build a 3D model from a short program. Change a dimension. Check what moved.**

Axiom is a programmable 3D modeling engine written in Rust. The same editable `.ax` source drives a Windows desktop app, a command-line tool and a local MCP server for AI agents.

[Download Studio for Windows](https://github.com/DavidRDudas/Axiom/releases/download/v0.2.0/AxiomStudio-v0.2.0-windows-x64.msi) · [Build from source](#build-from-source) · [Explore examples](examples/) · [Connect an agent](docs/agent.md) · [MIT license](LICENSE)

[![Two articulated desk lamps rendered in Axiom. The teal lamp bends at the elbow while the orange lamp stays in place.](docs/gallery/atelier.gif)](examples/atelier.ax)

**One edit, two lamps.** The teal and orange lamps are instances of the same assembly. The animation changes only `sea__bend`, from −96° to −74° and back. Axiom solves the hinges and renders every pose from the [original program](examples/atelier.ax). [Full-size still](docs/gallery/atelier.png) · [Reproduce the animation](CONTRIBUTING.md#readme-animation)

## Studio Preview · v0.3.0-dev.4

Open **Example library → Flow plate**. Choose **02 Through → Fit profile**, select point 1 and drag a gold handle to reshape the opening. Select point 2 to change the arc. Apply the cut, then open **05 Fillet × 4** to adjust the four edges together. [Open the model](examples/flow-plate.ax) · [Sketch arcs and splines](studio/README.md#arcs-and-splines)

[![Axiom Studio showing a plate with a curved window, two chamfered holes and a rounded rim. The four rim edges share one feature in history.](docs/gallery/flow-plate.png)](studio/README.md#connected-and-variable-fillets)

- **Find a conflict.** Try adding a 41 mm distance between points 1 and 2 of the window. Studio [names both conflicting rules](docs/gallery/curve-diagnosis.png) and keeps the 32 mm dimension. [Read the diagnosis](studio/README.md#diagnose-a-sketch).
- **Vary a radius.** Open [Variable fillet](examples/variable-fillet.ax). Change the start, midpoint or end radius on a single straight edge. [See the supported edge finishes](studio/README.md#connected-and-variable-fillets).
- **Sketch on a slope.** Change the 70° angle in [Angled bracket](examples/angled-bracket.ax) to 60°. The [boss and bore](docs/gallery/sketch-boundary.png) follow the wall. Try [stacked pads](examples/mounting-block.ax) or [automatic margin repair](docs/gallery/sketch-repair.png).

[Build the preview from this branch](CONTRIBUTING.md). The published installer below remains at v0.2.0. To export the flow plate from this checkout, choose a fresh filename.

```sh
cargo run --locked --release -- export examples/flow-plate.ax --out target/flow-plate.stl --json
```

## Try it in Studio

**[Axiom v0.2.0](https://github.com/DavidRDudas/Axiom/releases/tag/v0.2.0)** · [Portable ZIP](https://github.com/DavidRDudas/Axiom/releases/download/v0.2.0/AxiomStudio-v0.2.0-windows-x64.zip) · [Checksums](https://github.com/DavidRDudas/Axiom/releases/download/v0.2.0/SHA256SUMS.txt) · [Native tests](https://github.com/DavidRDudas/Axiom/actions/workflows/native.yml)

Build a [bearing mount](examples/mount.ax) in the guided first project. Click the dimension in the viewport, move the bolt holes, then cut the bore through the collar and base. Inspect the meshes and save an editable model. Drag a parameter label to preview a new value. Press Enter to apply or Escape to discard.

[![Axiom Studio showing a bearing mount with the 72 mm bolt spacing called out above its two mounting holes](docs/gallery/first-project.png)](studio/README.md#first-project)

Run the MSI and open **Axiom Studio** from Start. For portable use, extract the whole ZIP and run **Axiom Studio.exe**. Both Windows x64 builds are unsigned and require .NET Framework 4.8. Studio Preview installs separately. To try a simulation, open **Example library → Linear carriage**.

The [Studio guide](studio/README.md) covers exact dimensions, navigation, simulation and rendering. No terminal or AI account is required.

## Build from source

Use current stable Rust and Cargo. On Windows use the MSVC toolchain or install the GNU binutils for your Rust target. CPU modeling, checks and final renders work headlessly. Interactive preview requires a compatible GPU.

```sh
git clone --branch v0.2.0 https://github.com/DavidRDudas/Axiom.git
cd Axiom
cargo build --locked --release --workspace --bins --examples
cargo run --locked --release -- solve examples/atelier.ax --set sea__bend=-74deg --contacts
cargo run --locked --release -- render examples/atelier.ax --set sea__bend=-74deg --width 800 --height 490 --samples 16 --seed 27 --denoise --out target/lamp.png
```

Outputs use fresh filenames. Pick a new path when repeating an export or render. To build Studio locally, run `.\studio\build.ps1` from PowerShell after the release build. The script creates `target/AxiomStudio.zip`.

## From a dimension to a mesh

Save this as `block.ax` in the project root.

```text
param width = 80mm
block = box(width, 20mm, 30mm)
```

```sh
cargo run --locked --release -- validate block.ax --json
cargo run --locked --release -- export block.ax --set width=120mm --out target/wider.glb
```

The override leaves the source intact. For a more involved part, [the mug](examples/mug.ax) uses one radial profile to define its lip, wall and foot. Try changing its height and checking the exported geometry with a separate reader.

```sh
cargo run --locked --release -- export examples/mug.ax --out target/mug.glb
cargo run --locked --release -- export examples/mug.ax --out target/mug.obj
cargo run --locked --release --example verify -- target/mug.glb target/mug.obj
```

## Explore the engine

| [Halo](examples/halo.ax) | [Tide](examples/tide.ax) | [Stonebridge](examples/stonebridge.ax) |
|---|---|---|
| [![Twisted teal lamp with a luminous globe](docs/gallery/halo.png)](examples/halo.ax) | [![Glass and wood materials in Tide](docs/gallery/tide.png)](examples/tide.ax) | [![A generated town and bridge over a river](docs/gallery/stonebridge.png)](examples/stonebridge.ax) |
| Blend implicit forms and mesh geometry. | Trace refraction, light and procedural finishes. | Generate a town from repeatable seeds. |

- **Assemblies** — [Chair](examples/chair.ax) and [Table](examples/table.ax) use dimensions and constraints. Inspect rotational and positional residuals with `solve --contacts --json`.
- **Motion** — [Shuttle](examples/shuttle.ax) has a deliberate collision. Run the two checks below. The first reports a violation at one second. Raising the stop clears the tested motion.
- **Game assets** — [Aster](examples/sword.ax) demonstrates UV generation, texture baking, simplification and collision geometry.

```sh
cargo run --locked --release -- motion examples/shuttle.ax --motion examples/shuttle.json --check examples/shuttle.check.json --json
cargo run --locked --release -- motion examples/shuttle.ax --motion examples/shuttle.json --check examples/shuttle.check.json --set lift=50mm --json
```

## Connect an AI agent

Point an MCP client at the absolute path of the built `axiom` executable with the single argument `serve`. It communicates over standard input and output. No listener or model API key is needed.

```json
{
  "mcpServers": {
    "axiom": {
      "command": "/absolute/path/to/target/release/axiom",
      "args": ["serve"]
    }
  }
}
```

Try asking the agent to create an 80 mm block, record a checkpoint, widen it to 120 mm and compare the revisions before exporting. Failed edits preserve the previous solved model. See the [protocol walkthrough](docs/agent.md) for actual requests.

## Scope and limitations

The modeling language, file formats and tooling can change. The kernel builds triangle meshes. Resolution, sampling and floating-point tolerances matter. Inverse modeling, mechanical predictions and automated redesign are experimental. Independent measurements have exposed substantial errors under changed operating conditions. Do not use this release to approve fabrication, safety or operating limits.

[Language reference](docs/language.md) · [Architecture](ARCHITECTURE.md) · [Checks and measurements](BENCHMARKS.md) · [Limitations](KNOWN_LIMITATIONS.md) · [Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md)

Original Axiom code is available under the [MIT license](LICENSE). See [third-party notices](THIRD_PARTY.md) for dependency terms and data attribution.
