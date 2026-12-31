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
| [Export](crates/axiom-export) and [game](crates/axiom-game) | GLB, OBJ and binary STL serialization, baking, levels of detail and collision geometry. |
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

## Sketch projects

[Studio](studio/SketchPlan.cs) serializes ordered profiles, their supports, edge treatments and constraints in versioned comments. Ordinary bindings describe the resulting geometry. Graphical edits require the list to reproduce the complete source after line-ending normalization. Applying a sketch evaluates the proposed program and verifies a single closed shell with the expected through-hole count before committing an undo step. Earlier plate programs retain the original format.

[Picking](studio/FaceSelection.cs) intersects a camera ray with the displayed rest mesh using the [Möller–Trumbore algorithm](https://doi.org/10.1080/10867651.1997.10487468) and follows shared edges to collect coplanar triangles. The selection expires on rebuild. Standard placements store a base face and an earlier support index. [Local frames](studio/SketchFrames.cs) recover its position from the current stock dimensions and pad heights. This ordering prevents dependency cycles.

[Sketch constraints](studio/SketchConstraints.cs) propagate coordinate equalities, resolve fixed vertices and reapply centering before [profile construction](studio/SketchProfiles.cs). This step is independent of the Rust assembly solver. Profile corners use tangent arcs or straight setbacks. Multiple rings describe a rounded or beveled rim. The generated program uses the existing extrusion, loft, revolution, union and difference operators. See the [mounting block](examples/mounting-block.ax).

A [picked patch](studio/SketchSurface.cs) keeps its origin, outward normal and boundary loops. The editor derives an orthonormal frame and applies the corresponding X and Y rotations to ordinary tool solids. [Selected edges](studio/SketchBlend.cs) use the signed dihedral angle for a straight sweep or a meridian section for a circular revolution. A [version 3 history](studio/SketchHistory.cs) can retain a single-solid source program. Studio evaluates changed operation prefixes before reattaching a feature. An unresolved reference aborts the transaction.

The [numerical sketch solver](studio/SketchSolver.cs) eliminates locked and linked coordinates before solving point, line and construction circle relations simultaneously. It uses a damped least-squares step and estimates the remaining degrees of freedom from the Jacobian rank. Output coordinates are checked again after rounding. No meshing calls occur inside the solve. See the [angled bracket](examples/angled-bracket.ax) and [relation controls](studio/README.md#geometric-sketch-relations).

[Version 4 history](studio/SketchHistory.cs) adds outgoing [arc and cubic spans](studio/SketchCurves.cs), connected edge selections and three radius stations. Earlier histories remain readable. A numbered point owns its outgoing span, so moving a knot moves its relative handles. The solver works on knots and chords. [Diagnosis](studio/SketchDiagnosis.cs) tests local row independence, identifies direct contradictions and retries a bounded number of reduced systems without committing any trial.

An [edge run](studio/SketchChains.cs) builds one intersection mask from parallel sections of the convex cap. A positive junction radius fixes the upright center and shrinks its section with the inset. A variable fillet instead scales a local cutting profile along one straight edge. Both emit ordinary Axiom lofts and retain the original sketch commands. The [Studio guide](studio/README.md#preview-limits) describes the sampling budgets.

[Version 5 history](studio/SketchHistory.cs) retains the picked run, three rim radii and optional foot radius. The [language](crates/axiom-language/src/lib.rs) delegates [blend_rim](docs/language.md#variable-rim-blends) to [the mesh operation](crates/axiom-csg/src/rim.rs). Full-height prismatic stock keeps its original construction. For [interrupted walls](crates/axiom-csg/src/rim/interrupted.rs) the engine walks each pair of adjacent walls to the first break. It trims the common support and shares the foot samples with that face. Holes and resumed edges below the opening keep their own boundaries. Version 4 constant convex runs still emit the original mask.

[Version 6](studio/SketchPath.cs) stores the ordered 3D path for display. [blend_path](docs/language.md#variable-blends-along-curves) retraces the directed seed on the current mesh. The [kernel](crates/axiom-csg/src/rim/path.rs) intersects the neighboring triangles with each section plane, interpolates radii by path length and stitches sampled circular arcs to the adjacent strips. Planar patches use constrained Delaunay triangulation. Both operations check the final shell for topology, genus and intersections.

If the original attachment folds a strip, the [multi-row construction](crates/axiom-csg/src/rim/path/bands.rs) follows pairs of triangles away from the crease. It tries both diagonal directions and favors transverse rows. All columns use the same longitudinal cubic weights. Each planar section uses chord-length cubic Hermite profiles with shared derivatives at row boundaries. A damped Newton solve intersects the two normal offsets at the requested radius. Each of at most 4,096 sections uses 66 chords with shorter contact steps and shares the contact vertices with the reconstructed flanks. The outer half of each rebuilt flank eases back to the retained chord. This preserves the surrounding mesh boundary while allowing movement inside it. The [STL audit](studio/tests/verify-patches.py) checks edge pairing and measures normal jumps on the exported triangles.

When row alignment fails, the [patch walk](crates/axiom-csg/src/rim/path/bands/patch.rs) floods each smooth flank and follows triangle intersections from the crease to an ordered outer boundary. It uses vertex and edge identifiers to resolve shared crossings. A matched pair of outside rails can supply a rotating frame on open lofts. Otherwise the cut follows the local path bisector. Resampled profiles follow this frame with a bound on axial drift. Section spacing responds to both turning and twist. The output joins the new samples to the retained boundary by merging ordered edge midpoints, including when the edge counts differ. The [spiral audit](studio/tests/verify-spiral.py) compares these triangles with a helix and two circular profiles.

The [STL writer](crates/axiom-export/src/stl.rs) rotates (X, Y, Z) to (X, −Z, Y), converts to millimetres and validates the combined geometry at single precision. Triangle normals are derived after rounding. The CLI reports the exported axis, units and maximum position error separately from the source dimensions. See the [binary STL layout](https://www.loc.gov/preservation/digital/formats/fdd/fdd000505.shtml).
