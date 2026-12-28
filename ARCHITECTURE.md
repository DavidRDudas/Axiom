# From a program to a model

An Axiom scene starts as a compact, unit-aware [program](docs/language.md). Models use metres internally and a positive Y up axis. A command-line invocation evaluates a fresh program. The desktop shell and agent interface offer different ways to edit and examine the result.

| Layer | Responsibility |
|---|---|
| [Language](crates/axiom-language) | Parses expressions, parameters, assemblies, constraints and export selections. Maintains source-level edits. |
| [Scene](crates/axiom-scene) | Named entities, dependencies, evaluated geometry and incremental reuse. |
| [Constraints](crates/axiom-constraints) | Solves numerical placement constraints independently of mesh construction. |
| [Geometry](crates/axiom-geometry) | Mesh primitives, topology, validation, closest surfaces and acceleration structures. |
| [CSG](crates/axiom-csg) and [fields](crates/axiom-field) | Solid operations, implicit modeling, sampling and conversion. |
| [Render](crates/axiom-render) and [GPU](crates/axiom-gpu) | CPU path tracing and interactive rendering. |
| [Export](crates/axiom-export) and [game](crates/axiom-game) | GLB and OBJ serialization, baking, levels of detail and collision geometry. |
| [World](crates/axiom-world) and [motion](crates/axiom-motion) | Seeded environments, poses, dynamics, kinematics and engineering experiments. |
| [Inverse](crates/axiom-inverse) | Experimental reconstruction from geometric evidence and registered observations. |
| [CLI](crates/axiom-cli) and [agent](crates/axiom-agent) | Command dispatch, JSON reports, local MCP tools and revision management. |
| [Studio](studio) | Windows WPF shell using the local command-line engine. |

## Follow an edit

1. Open [Atelier](examples/atelier.ax). Two placements share an assembly definition. Each instance gets a namespace.
2. Override `sea__bend`. The solver updates the frames associated with the teal arm. Translation residuals use metres and rotation residuals use radians.
3. Request `--contacts` for optional pair queries. Check the coverage flags and the list of unchecked conditions separately from convergence.
4. Render the evaluated scene or export its mesh. Changing a parameter does not require editing vertices. GLB coordinates are rounded to the interchange precision.
5. In a persistent [agent session](docs/agent.md), submit related changes in one revision-checked transaction. Inspect the result or restore a previous checkpoint.

A passing screen only describes the checks performed. See the [limitations](KNOWN_LIMITATIONS.md).
