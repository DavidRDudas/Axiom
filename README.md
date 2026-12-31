# Axiom

**Build a 3D model from a short program. Change a dimension. Check what moved.**

Axiom is a programmable 3D modeling engine written in Rust. The same editable `.ax` source drives a Windows desktop app, a command-line tool and a local MCP server for AI agents.

[Download Studio for Windows](https://github.com/DavidRDudas/Axiom/releases/download/v0.3.0/AxiomStudio-v0.3.0-windows-x64.msi) · [Build from source](#build-from-source) · [Explore examples](examples/) · [Connect an agent](docs/agent.md) · [MIT license](LICENSE)

[![Two articulated desk lamps rendered in Axiom. The teal lamp bends at the elbow while the orange lamp stays in place.](docs/gallery/atelier.gif)](examples/atelier.ax)

**One edit, two lamps.** The teal and orange lamps are instances of the same assembly. The animation changes only `sea__bend`, from −96° to −74° and back. Axiom solves the hinges and renders every pose from the [original program](examples/atelier.ax). [Full-size still](docs/gallery/atelier.png) · [Reproduce the animation](CONTRIBUTING.md#readme-animation)

## New in v0.3.0

[Windows installer](https://github.com/DavidRDudas/Axiom/releases/download/v0.3.0/AxiomStudio-v0.3.0-windows-x64.msi) · [Portable ZIP](https://github.com/DavidRDudas/Axiom/releases/download/v0.3.0/AxiomStudio-v0.3.0-windows-x64.zip) · [Release notes](docs/release-v0.3.0.md) · [Report a problem](https://github.com/DavidRDudas/Axiom/issues/new) · [Known limits](KNOWN_LIMITATIONS.md)

**Sketch a part and export it for printing.** Draw on a flat face, extrude a pad, cut a pocket and adjust the dimensions through feature history. [Build a mounting plate](studio/README.md#from-sketch-to-stl) to try margin repair and export a binary STL in millimetres.

**Round the edge of a twisted part.** In Studio, open **Example library → Spiral fin → 02 Curve fillet**. The fin turns 65° over 96 mm. Reduce the midpoint radius from 6 to 4 mm and watch the crest narrow while the ends stay at 2 and 3 mm. [Try the edit](studio/README.md#spiral-fin) · [Read the source](examples/spiral-fin.ax)

[![Axiom Studio displaying the Spiral fin with its curved crest and editable feature history.](docs/gallery/spiral-fin.png)](studio/README.md#spiral-fin)

**Printing the fin?** PrusaSlicer warned of low bed adhesion in the upright orientation. Review placement and brim settings in your slicer. [Both slicers completed the layer checks](BENCHMARKS.md#offline-layer-checks-on-the-candidate). Physical printing remains untested.

The fillet follows unevenly spaced triangles on both sides of a crease. On the Contour wheel, the largest measured change in triangle normals where the fillet meets a flank fell from 0.961° to 0.176°. The mesh grew from 86,400 to 116,544 triangles. [See the measurements and limits](BENCHMARKS.md#spiral-fin).

**Round both sides of a curved rim.** Open **Example library → Contour wheel → 02 Curve fillet**. Change **Midpoint radius** from 6 to 4 mm and choose **Apply finish**. The contact moves across several rows of triangles on each side while the seam stays at 2 mm. [Try the wheel](studio/README.md#fillets-across-curved-supports) · [Read its source](examples/contour-wheel.ax)

[![The Contour wheel in Axiom Studio with the editable loop fillet in its feature history.](docs/gallery/contour-wheel.png)](examples/contour-wheel.ax)

On the wheel, the largest measured change in triangle normals across adjacent sections was 0.775°. The largest sampled surface error between sections was 0.00142 mm. These [measurements](BENCHMARKS.md#wheel-contact-comparison) apply to this mesh. Other profiles and coarser inputs can show more faceting.

### More projects to try

**Change a fillet along a 3D curve.** Open **Example library → Swept rail → 02 Curve fillet**. Change **Midpoint radius** from 7 to 4 mm and apply. The ends stay at 2 and 3 mm as the rail climbs and bends. [Try the controls](studio/README.md#following-a-curve) · [Read the program](examples/swept-rail.ax) · [Try a closed flange](examples/curved-flange.ax)

[![Axiom Studio showing the swept rail with Start, Mid and End labels along a cyan, nonplanar crease.](docs/gallery/swept-rail.png)](studio/README.md#following-a-curve)

**Stop where the wall ends.** In **Window housing → 02 Blend × 4**, change **Foot radius** from 4 to 6 mm. Three branches reach the shelf. The fourth stops above a side opening. Orbit underneath and look through the tunnel. [Open the housing](examples/window-housing.ax) · [See how to select the branches](studio/README.md#shelves-and-side-openings)

[![Window housing with a tunnel, three long rounded corners and a short round above the side opening.](docs/gallery/window-housing.png)](examples/window-housing.ax)

- [Elbow plate](examples/elbow-plate.ax) follows an inside turn. [Branch plate](examples/branch-plate.ax) joins three variable fillets. [Compare junctions and miters](studio/README.md#branches-and-inside-turns).
- [Flow plate](examples/flow-plate.ax) has editable arcs and splines. Drag a cubic handle or change the arc rise. Add a conflicting dimension to [see which rules disagree](docs/gallery/curve-diagnosis.png).
- [Angled bracket](examples/angled-bracket.ax) carries a [boss and bore](docs/gallery/sketch-boundary.png) on a sloped wall. Try [stacked pads](examples/mounting-block.ax) or [automatic margin repair](docs/gallery/sketch-repair.png).

To export the rail from the command line, choose a fresh filename.

```sh
cargo run --locked --release -- export examples/swept-rail.ax --out target/swept-rail.stl --json
```

## Try it in Studio

**[Axiom v0.3.0](https://github.com/DavidRDudas/Axiom/releases/tag/v0.3.0)** · [Portable ZIP](https://github.com/DavidRDudas/Axiom/releases/download/v0.3.0/AxiomStudio-v0.3.0-windows-x64.zip) · [Checksums](https://github.com/DavidRDudas/Axiom/releases/download/v0.3.0/SHA256SUMS.txt) · [Native tests](https://github.com/DavidRDudas/Axiom/actions/workflows/native.yml)

Build a [bearing mount](examples/mount.ax) in the guided first project. Click the dimension in the viewport, move the bolt holes, then cut the bore through the collar and base. Inspect the meshes and save an editable model. Drag a parameter label to preview a new value. Press Enter to apply or Escape to discard.

[![Axiom Studio showing a bearing mount with the 72 mm bolt spacing called out above its two mounting holes](docs/gallery/first-project.png)](studio/README.md#first-project)

The MSI upgrades v0.2.0 in place. Keep your projects outside the installation folder. Open **Axiom Studio** from Start. For portable use, extract the whole ZIP and run **Axiom Studio.exe**. Both Windows x64 builds are unsigned and require .NET Framework 4.8. Studio Preview installs separately. To try a simulation, open **Example library → Linear carriage**.

The [Studio guide](studio/README.md) covers exact dimensions, navigation, simulation and rendering. No terminal or AI account is required.

## Build from source

Use current stable Rust and Cargo. On Windows use the MSVC toolchain or install the GNU binutils for your Rust target. CPU modeling, checks and final renders work headlessly. Interactive preview requires a compatible GPU.

```sh
git clone --branch v0.3.0 https://github.com/DavidRDudas/Axiom.git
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
