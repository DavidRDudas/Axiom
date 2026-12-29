# Roadmap

## In Axiom

The release includes the parametric modeler, assembly solver, CPU renderer, interactive GPU preview, local MCP server, hybrid geometry, game-asset export, procedural worlds, motion experiments and a Windows editor. The [examples](examples/) exercise individual capabilities. The CLI and language are still evolving.

## v0.3.0 preview

[Sketch modeling](studio/README.md#from-sketch-to-stl) introduces one extruded base, editable cuts, planar face selection and suggested stock enlargement for insufficient edge margins. The CLI and Windows editor export binary STL in millimetres. Next, test the full workflow in slicers and extend feature placement to side faces with an explicit local coordinate frame.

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
