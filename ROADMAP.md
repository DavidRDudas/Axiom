# Roadmap

## In Axiom

The release includes the parametric modeler, assembly solver, CPU renderer, interactive GPU preview, local MCP server, hybrid geometry, game-asset export, procedural worlds, motion experiments and a Windows editor. The [examples](examples/) exercise individual capabilities. The CLI and language are still evolving.

## v0.3.0 preview

[Studio](studio/README.md#arcs-and-splines) supports planar sketches in any orientation, arcs and cubic splines, dependent pads and cuts, constraint diagnosis and binary STL export in millimetres. The [elbow plate](examples/elbow-plate.ax) demonstrates a variable radius through inside and outside turns. The [branch plate](examples/branch-plate.ax) joins three changing radii on two rim edges and the upright between them.

[Swept rail](examples/swept-rail.ax) and [Curved flange](examples/curved-flange.ax) follow open and closed creases on tessellated surfaces. The [window housing](examples/window-housing.ax) ends three branches on a shelf and one at a side opening.

Next, trim across multiple triangle rows on curved supports and measure deviation between sections against the original surface. Compare the elbow, bracket and mounting block layer by layer in two slicers.

## v0.2.0

Version 0.2.0 adds a guided bearing mount, editable viewport dimensions, preview and discard for literal parameters, a per-user Windows installer and native GitHub Actions tests. See the [Studio guide](studio/README.md#first-project).

## Priorities for the next release

- Expand testing across Windows display scales, input devices and GPU adapters. Keep adapter reports separate from the automated Linux, macOS and Windows CPU tests.
- Collect minimal examples of failed or slow Boolean operations. Add a regression for each fix.
- Improve the first modeling session in Studio and make solver diagnostics easier to act on.
- Test agent edits with real projects and document compatibility changes.
- Measure how frequently exported meshes retain their intended dimensions and relationships in downstream tools.

## Experimental work

Inverse modeling can reconstruct a restricted class of measured features. Further work needs unseen objects and independent camera views. Mechanical prediction needs separate physical assemblies, known loads, repeatable mounting records and controller conditions. See [measurements](BENCHMARKS.md) before interpreting those estimates.
