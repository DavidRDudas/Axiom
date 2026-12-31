# Verification history

## v0.3.0 · Stable build checks

The stable build uses the same modeling and export code as [RC.1](#spiral-fin). The Windows package returns to the stable installation path. Packaging versions, customer instructions and upgrade verification changed.

- On Windows x64, formatting and Clippy passed with warnings denied. The locked workspace passed 500 tests in each of debug and release. The release build included all binaries and examples. Studio passed 960 assertions.
- The independent GLB and OBJ reader checked 184 objects across 27 Studio pairs. Directed edges paired, volumes were positive and the maximum position discrepancy was 7.49 × 10⁻⁹ m. Compared with the local RC.1 run, all 22 STL files and all 29 OBJ files matched byte for byte. All 27 GLBs had identical binary payloads and the same JSON after accounting for the new generator version. The separate mug workflow gave the same result.
- With contact queries enabled the 2 m table, chair and −74° atelier solved 10, 120 and 946 pairs with complete coverage. Maximum translation residuals were 5.56, 5.56 and 2.78 × 10⁻¹⁷ m, all with zero rotation error. The 320 × 196 atelier PNG at four samples and seed 27 matched RC.1. The stdio session completed 14 calls.
- The NVIDIA GeForce RTX 3080 Ti on Vulkan passed the 386 × 254 comparisons with 0.387–0.539 s setup. The 640 × 480 preview took 0.474 s setup and 1.954 s for 120 frames. These are local desktop measurements.
- All 91 files in the locally built portable ZIP matched the extracted MSI. The shipping entry point passed its guide and sketch dialogs. The extracted CLI reproduced the eight reference STLs, matched v0.2.0 topology and evaluation results on 358 parts from 18 examples, and solved the previous bearing mount at 80 mm with a complete contact query.
- The [hosted Windows test](studio/tests/installer.ps1) checks the v0.2.0 MSI against its published SHA-256, installs it on a disposable runner, copies a project outside the installation, and runs the upgrade. For stable builds it checks the old product has been deregistered, the new product is installed, all files match the ZIP and the shortcut resolves. It edits the saved mount, checks both residuals and contact coverage, removes Studio and checks the saved project hash. See [native test runs](https://github.com/DavidRDudas/Axiom/actions/workflows/native.yml?query=branch%3Amain) for hosted results.

## v0.3.0-rc.1 · Windows x64

### Spiral fin

The [loft](examples/spiral-fin.ax) turns 65° in 32 intervals over 96 mm. Two circular flanks of radius 40 mm meet on an 18 mm helical crest. The fillet changes from 2 to 6 to 3 mm. The [independent reader](studio/tests/verify-spiral.py) decodes binary STL, checks directed edge pairs, nonzero triangle areas and Euler characteristic, then undoes the twist at each height. The analytic reference uses the [wheel construction](#contour-wheel) with crest distance 18 mm and a radius law evaluated at the normalized height. The arc has 66 chords. Its two end chords each span one eighth of an interior angular step.

To vary the triangulation, move each interior flank sample j to j + A sin(πj/14) sin(1.73i) at station i before computing the circular coordinates at 0.02 radian spacing. Endpoints stay fixed. Test A = 2, 4 and 6 for each angle below. Beta.2 accepted all four A = 2 cases and incorrectly reported insufficient support on all four A = 4 cases. RC.1 accepted all eight. Both rejected all four A = 6 cases for crossing profile edges with no STL. Measurements below use A = 4. Errors are distances to the corresponding ideal point in mm. Angular columns are maximum changes in **unsmoothed triangle normals** in degrees.

| Twist | Sections | Triangles | Arc vertices | Diagonal midpoints | At contact | Across section |
|---:|---:|---:|---:|---:|---:|---:|
| 0° | 129 | 31,478 | 0.0000040 | 0.0014583 | 0.311036° | 0.347223° |
| 15° | 142 | 34,624 | 0.0000042 | 0.0014841 | 0.432880° | 0.261002° |
| 35° | 146 | 35,592 | 0.0000083 | 0.0014561 | 0.596140° | 0.242260° |
| 65° | 225 | 54,710 | 0.0000490 | 0.0010416 | 0.534279° | 0.286118° |

The 65° case covers 15,075 arc vertices, 14,784 diagonal midpoints, 448 contacts and 14,718 internal section edges. RMS errors were 0.0000113 mm, 0.0007257 mm, 0.414622° and 0.149083° respectively. The 66 original outer rail positions agreed within 0.000001 mm. A first attempt using only crease bisectors recovered the untwisted example and failed the other three. Using corresponding outer rails to orient the planes recovered all four. The first 65° success had 97 sections, 23,734 triangles, a 1.092846° contact jump and 0.494567° across sections. Denser sampling under twist and one-sided quadratic end derivatives reduced both.

The Rust tests also split selected triangles off center on a closed wheel and split one outer edge to change the rail count. They check reverse traversal, a 7 rad/m twist, preserved rim vertices, shell topology, material retention and refusal on a material change. The language history test checks fresh evaluation after an edit, failed edit rollback, undo and redo.

### Wheel contact comparison

The original 96-panel [Contour wheel](examples/contour-wheel.ax) uses the same radius law and probe locations in profile angle as [beta.2](#contour-wheel). Sampling density changes along and across the crease. Blender 4.5.3 tested the exported faces. Each entry below is a maximum.

| Measure | Beta.2 | RC.1 | RC.1 samples |
|---|---:|---:|---:|
| Contact normal change | 0.960530° | 0.176196° | 960 |
| Across a section | 0.969633° | 0.775362° | 31,680 |
| Along arc | 1.781751° | 1.767766° | 31,200 |
| Diagonal | 0.068079° | 0.066732° | 31,680 |
| Tested flank edges | 1.913716° | 1.738795° | 77,760 |
| Radial and axial position | 0.0000174 mm | 0.0000164 mm | 32,160 |
| Full 3D position | 0.0001634 mm | 0.0001675 mm | 32,160 |
| Between sections | 0.0018177 mm | 0.0014162 mm | 31,680 |
| Flank probes | 0.0077477 mm | 0.0007882 mm | 960 |

Contact and cross-section RMS angles were 0.118169° and 0.653678°. The peak contact angle fell 81.7%. Triangle count grew 34.9%, from 86,400 to 116,544, and full 3D vertex error increased slightly. With 480 sections and shorter contact chords, two intermediate flank transitions missed the prior 0.008 mm probe limit at 0.008280 and 0.008430 mm. The selected cubic transition allows up to four extra spans.

| Input panels | Sections | Triangles | Peak between (mm) | Peak on flank (mm) | Contact | Across section | Flank edges |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 48 | 480 | 116,352 | 0.0016157 | 0.0009799 | 0.178360° | 0.780302° | 3.444762° |
| 96 | 480 | 116,544 | 0.0014162 | 0.0007882 | 0.176196° | 0.775362° | 1.738795° |
| 192 | 576 | 140,160 | 0.0011906 | 0.0006379 | 0.169261° | 0.646026° | 0.881746° |
| 384 | 768 | 187,392 | 0.0009785 | 0.0005093 | 0.159962° | 0.484041° | 0.676900° |

Each comparison samples one family of parts. Shared vertices give positional continuity. Facets still have measurable normal jumps. These probes give no guarantee of exact G1 or G2 continuity, deviation everywhere on the flank or physical print quality.

Use fresh output paths after the [release build](CONTRIBUTING.md#windows-desktop). The first three checks need only Python 3.9+ and the CLI. For Blender use the checks directory from a fresh Studio test build.

```powershell
target/release/axiom.exe export examples/spiral-fin.ax --out target/spiral-fin.stl --json
python studio/tests/verify-spiral.py target/spiral-fin.stl
python studio/tests/verify-spiral.py --sweep target/release/axiom.exe target/SpiralChecks
blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python studio/tests/verify-patches.py -- target/StudioChecks/checks target/release/axiom.exe target/RcWheel
```

### Candidate checks

- Formatting, Clippy with warnings denied, 500 locked workspace tests per profile (debug and release) and the locked release build of binaries and examples passed. A separate clean source tree with an external Cargo directory passed the two file I/O tests and standalone export comparison without a pre-existing source-local target folder.
- Studio passed 960 assertions. The picked crease recreated the saved fin, a 4 mm edit applied and a 10 mm edit preserved the applied solid and history. Twenty earlier STL fixtures outside the wheel matched beta.2 byte for byte. All 27 GLB/OBJ pairs (184 objects) agreed at rounded OBJ precision, with paired edges, positive volumes and maximum position discrepancy 7.49 × 10⁻⁹ m. Blender repeated 38,606 surface measurements, three tunnel rays, 4,188 rim rays, 164 curved probes and 22 angled probes.
- All 18 original v0.2.0 programs matched the saved baseline for evaluation status and per-part topology. Table at 2 m width, chair and atelier at −74° had complete contact coverage for 10, 120 and 946 pairs, respectively. Maximum translation residuals were 5.56, 5.56 and 2.78 × 10⁻¹⁷ m, with zero rotation error. The mug passed both readers. The stdio session completed 14 calls. The 320 × 196 atelier render at four samples and seed 27 matched the previous PNG exactly.
- The RTX 3080 Ti on Vulkan passed the 386 × 254 comparisons with 0.355–0.422 s setup. The 640 × 480 preview took 0.360 s setup and 1.943 s for 120 frames.
- SHA-256 matched all 91 files across staging, portable ZIP, administratively extracted Preview MSI and extracted test-only stable upgrade MSI. The Preview application passed the guide and sketch dialogs from extraction. The extracted CLI exported eight STLs and reproduced the Studio wheel and fin bytes, the mug GLB and OBJ and the seeded render. MSI tables confirmed separate Preview identity and v0.2.0 upgrade detection in the test package. Actual installer transactions and the Linux and macOS jobs still need the [hosted workflow](.github/workflows/native.yml).
- The workflow's CPU step ran locally in Git Bash against the clean source copy, including the twelve generated lofts and three GLB/OBJ comparisons. All eight workflow STLs were byte-identical between the workspace release build and the extracted Preview engine.

### Offline layer checks on the candidate

The [layer script](studio/tests/slice-check.mjs) repeated the [beta.2 method and settings](#offline-slicer-comparison) with PrusaSlicer 2.9.8 and OrcaSlicer 2.5.5 and the engine extracted from the Preview MSI. Both completed five parts plus the alternate bracket, for 2,084 layers total. Each run kept the existing limits of 0.10 mm path to contour, 0.25 mm contour to path and 0.20 mm span discrepancy. Results below are maxima in mm after one first-layer translation for the whole part.

| Part | Layers per slicer | Prusa path → STL | Prusa STL → path | Orca path → STL | Orca STL → path | Worst X or Y span |
|---|---:|---:|---:|---:|---:|---:|
| Contour wheel | 67 | 0.01285 | 0.01300 | 0.01237 | 0.01238 | 0.01466 |
| Spiral fin | 480 | 0.01844 | 0.09086 | 0.01417 | 0.08869 | 0.09984 |

On the fin, Prusa's first-layer XY translation was (0.20912, 0.00518) mm and Orca's was (0.00962, 0.00268) mm. Before translation the maximum reverse deviations were 0.29560 and 0.09575 mm respectively. The other three models and the shifted bracket reproduced the beta.2 table to its displayed precision. PrusaSlicer warned of **low bed adhesion** on the upright spiral fin. The single-wall test intentionally omits brims, supports and infill. Do not send the test G-code to a printer. No physical print was measured.

## v0.3.0-beta.2 candidate · Windows x64

### Contour wheel

The [example](examples/contour-wheel.ax) starts with a 38 mm crest. Two circular flanks of radius 40 mm meet there. Each side has 14 strips spaced by 0.02 radians in the profile. The prescribed fillet radius varies from 2 to 6 to 2 mm. The public beta.1 CLI refused the old single-strip trim on this model. The candidate builds an 86,400-triangle wheel. A 10 mm midpoint runs out of support. Studio kept the prior source and undo history on that failed edit.

[Blender 4.5.3 LTS](studio/tests/verify-patches.py) imported the binary STL with mesh validation disabled. The mesh had positive signed volume, Euler characteristic 2 and manifold vertices. Each edge had two oppositely oriented incident faces. A second reader paired the exact float32 positions directly in the STL, including the closing seam. Changing one copy of a vertex broke that check. The CLI reported a maximum rounding displacement of 0.00000227 mm.

For a station with fillet radius r in mm, set d = 40/√2. The circle center lies at radial distance 38 − d + √((40 − r)² − d²) from the axis. Contact occurs at angles ±asin(d/(40 − r)). The analytic reference uses equal polar angles for the 384 sections. The mesh uses longitudinal cubic interpolation, so the 3D position check includes angular drift. Between sections, cast rays along the section circle radii at half angular and chord steps. On each flank, probe halfway in profile angle from contact to the original outer ring. Report absolute displacements in the probe direction. Angular results use the two incident triangle normals, without smoothing.

| Check on the 96-panel input | Samples | Maximum | RMS |
|---|---:|---:|---:|
| Radial and axial position | 24,960 | 0.0000174 mm | 0.0000093 mm |
| Full 3D position | 24,960 | 0.0001634 mm | 0.0001100 mm |
| Between sections | 24,576 | 0.0018177 mm | 0.0014701 mm |
| Flank probes | 768 | 0.0077477 mm | 0.0033554 mm |
| Normal change across a section | 24,576 | 0.969633° | 0.822548° |
| Normal change at a contact | 768 | 0.960530° | 0.888572° |
| Triangle diagonal | 24,576 | 0.068079° | 0.032576° |
| Between chords within the arc | 24,192 | 1.781751° | 1.627899° |
| Flank edges with both endpoints within 6.7 mm of the midplane | 54,720 | 1.913716° | 0.438348° |

The initial 192-section, 24-chord prototype had 27,264 triangles. Its maximum normal changes were 1.936049° across sections and 2.46228° at contacts. Between sections the largest sampled error was 0.0094044 mm. Increasing to 384 sections and 64 chords initially left a 6.1294° jump near the unmodified flank. The final construction spreads that correction over the outer half of the rebuilt support and retains up to two extra spans for the transition. The table below varies only the input angular density. Each output has 384 sections.

| Input panels | Triangles | Peak between sections (mm) | Peak flank probe (mm) | Peak across sections | Peak on tested flank edges |
|---:|---:|---:|---:|---:|---:|
| 48 | 85,824 | 0.0020183 | 0.0318298 | 0.975524° | 3.830434° |
| 96 | 86,400 | 0.0018177 | 0.0077477 | 0.969633° | 1.913716° |
| 192 | 87,552 | 0.0018046 | 0.0015980 | 0.968293° | 1.146052° |
| 384 | 89,856 | 0.0018042 | 0.0009572 | 0.967933° | 1.146027° |

Shared edges provide positional continuity. Normal changes remain visible to the measurement. These samples establish neither analytic tangency over the entire mesh nor a general distance bound. For reproduction, use a fresh Studio test build as in [Contributing](CONTRIBUTING.md#windows-desktop). The Python-only check needs no Blender or GPU.

```powershell
python studio/tests/verify-patches.py --stl target/StudioChecks/checks/wheel.stl
blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python studio/tests/verify-patches.py -- target/StudioChecks/checks target/release/axiom.exe target/WheelRefinement
```

### Offline slicer comparison

[The layer audit](studio/tests/slice-check.mjs) ran portable PrusaSlicer 2.9.8 and OrcaSlicer 2.5.5 on Windows x64. Both used a single classic 0.4 mm wall, 0.2 mm layers, no infill, top, bottom or support. The test reads positive relative extrusions in linear perimeter moves. It intersects the original STL triangles at mid-layer heights. Each direction samples every segment endpoint and midpoint, measures distance to the nearest segment on the other contour and reports the absolute difference from the expected 0.2 mm setback. Span error compares the path extent plus one width against the STL section. All table entries except layer counts are maxima in mm.

| Model | Layers per slicer | Prusa path → STL | Prusa STL → path | Orca path → STL | Orca STL → path | Largest X or Y span error across both |
|---|---:|---:|---:|---:|---:|---:|
| Elbow plate | 100 | 0.02352 | 0.02353 | 0.02077 | 0.02097 | 0.01000 |
| Angled bracket | 100 | 0.08343 | 0.14918 | 0.08335 | 0.14918 | 0.17214 |
| Mounting block | 195 | 0.08316 | 0.08316 | 0.08316 | 0.08316 | 0.01900 |
| Contour wheel | 67 | 0.01253 | 0.01291 | 0.01350 | 0.01350 | 0.01767 |
| Angled bracket with a 0.24 mm first layer | 100 | 0.08355 | 0.14907 | 0.08329 | 0.14919 | 0.17215 |

The audit records raw positions and applies one XY translation from first-layer bounding box centers to all layers. No rotation, scaling or per-layer fitting is applied. Prusa placed the bracket 0.61128 mm off the nominal X center and Orca 0.05528 mm. Before translation the bracket reverse discrepancies peaked at 0.71934 and 0.19573 mm respectively on the standard layers. Translation leaves span measurements unchanged.

An early reference calculation placed the 7.5 mm section just above a tangent edge at the base of the bore. Counting the doubled edge as a slot gave reverse discrepancies of 6.28147 and 6.28192 mm at commanded Z = 7.6 mm. The audit now computes nominal heights in integer micrometres, cancels exact opposite copies of an on-plane edge with both incident faces above it and saves the unfiltered discrepancy. The shifted first layer avoids that coincidence entirely. All 1,124 layer checks passed the fixture limits of 0.10 mm forward, 0.25 mm reverse and 0.20 mm span error. No part was printed. These profiles are for comparison only. Never send this G-code to a printer.

Run from the repository root using fresh output directories and the two console executables.

```powershell
node studio/tests/slice-check.mjs target/release/axiom.exe "PATH/prusa-slicer-console.exe" "PATH/orca-slicer.exe" target/SliceAudit
node studio/tests/slice-check.mjs target/release/axiom.exe "PATH/prusa-slicer-console.exe" "PATH/orca-slicer.exe" target/ShiftAudit --shift-bracket
```

### Regression and packaging checks

- Formatting, Clippy with warnings denied, the locked release build and 497 Rust tests per profile passed. [Studio](studio/tests/SurfaceTests.cs) passed 942 assertions. Blender repeated the earlier 4,910 surface measurements, three clear tunnel rays and 4,188 rim checks.
- All 26 Studio GLB/OBJ pairs passed the independent reader for 183 objects. Against the dev.6 suite, 32 sources, 20 STLs and 27 OBJs were byte-identical. All 25 earlier GLBs matched after excluding the generator version. The mug had 5,440 triangles with paired edges and matching rounded corners. The stdio benchmark completed 14 calls.
- The 2 m table, chair and atelier at −74° converged. Translation residuals were at most 5.56 × 10⁻¹⁷ m and rotation residuals were zero. Contact coverage was complete for 10, 120 and 946 pairs respectively. The 320 × 196 atelier render with four samples and seed 27 matched the beta.1 PNG byte for byte. The RTX 3080 Ti using Vulkan passed the 386 × 254 GPU comparisons with 0.338–0.379 s setup per diagnostic. The 640 × 480 orbit took 0.383 s setup and 1.960 s for 120 frames.
- The public v0.2.0 CLI and this candidate evaluated all 18 original ZIP examples covering 358 parts. Ten JSON reports matched exactly. Eight had numeric differences or changed intersection work counts. Bounds differed by at most 5.56 × 10⁻¹⁷ m, closest point coordinates by 4.45 × 10⁻¹⁶ m and intersection checks by one tested pair or 1,288 work units. Topology and outcomes agreed. The original mount with boltSpacing set to 80 mm had zero translation and rotation residuals and one complete contact query.
- All 90 staged files matched the portable ZIP and administratively extracted MSI. The shipping app passed the guide and sketch dialogs from extraction. Four packaged examples regenerated the same STLs. The MSI metadata check covered the preview identity, license and shortcut. Actual installation, side-by-side use, upgrading the stable build and removal still need a disposable Windows runner.

## v0.3.0-dev.6 · Spatial fillets and interrupted walls on Windows x64

[Studio](studio/tests/SurfaceTests.cs) passed 925 full-suite assertions including 50 surface checks. The 15 artifacts from the initial focused run matched the full run, including source, viewport captures and three export formats. Each of the three packaged examples regenerated exactly. Against dev.5, all 29 source files, 17 STLs and 24 OBJs in the earlier full checks folder matched byte for byte. The 22 earlier GLBs matched after normalizing only the generator version in memory.

### Independent STL measurements

[Blender 4.5.3 LTS](studio/tests/verify-surfaces.py) imported the following binary files with mesh validation disabled. All had the expected triangle count, manifold vertices, paired and consistently oriented edges, expected Euler characteristic and positive signed volume. The CLI intersection screens completed with zero suspect pairs.

| Example | Triangles | Signed volume in mm³ | Measurement | Largest absolute difference in mm |
|---|---:|---:|---|---:|
| [Swept rail](examples/swept-rail.ax) | 3,674 | 144,950.12925 | Radius fitted at 72 sections | 0.000012 |
| [Curved flange](examples/curved-flange.ax) | 3,326 | 101,100.36439 | Radius on 64 bisectors | 0.000009 |
| [Window housing](examples/window-housing.ax) | 14,448 | 202,965.97549 | Radius on 1,028 upright bisectors | 0.004260 |

The rail test transported the rectangular section independently along the input sweep and recovered the sharp corner of each arc from its STL tangents. A first attempt to identify rows by short edges alone also selected end-cap diagonals and links near the midpoint. The final check uses nearly collinear, equal chord pairs. It found 72 distinct sections of 25 vertices each, including all 13 source vertices and the midpoint. The largest distance from the recovered corner to the target polyline was 0.000011 mm.

The flange test also cast 64 rays halfway between the original angular stations. The largest absolute displacement along the bisector from the ideal circular stock with its requested fillet was 0.026771 mm. This includes faceting of the 64-sided stock. The housing test measured a branch ending 9.5 mm below the cap and three branches reaching the shelf at 21.5 mm. Three rays passed through the tunnel. Ten stock probes checked the edges of the tunnel, the roof, floor and sides of the opening, the shelf and the sharp corner below the opening. These are sample measurements on exported triangles. They give no global error or printing tolerance.

An additional 18 lofts joined two curved flanks along a noncircular closed edge. The [test generator](studio/tests/verify-surfaces.py) used 48, 72 or 96 vertices, three radial modulations and midpoint radii of 3 or 6 mm. All passed the same topology and volume checks. The maximum fitted radius error across 1,296 original section planes was 0.000023 mm. The three examples and lofts together supplied 38,606 scalar comparisons and three clear tunnel rays. The separate [dev.5 suite](studio/tests/verify-rims.py) repeated 4,188 ray checks on five more STLs.

To reproduce, use the full release CLI, Blender and two fresh folders. Omit the last two arguments to limit the measurements to the three Studio examples.

```powershell
./studio/build.ps1 -Test -Output target/SurfaceCheck
& './target/SurfaceCheck/Axiom Studio.exe' --surfaces
blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python studio/tests/verify-surfaces.py -- target/SurfaceCheck/checks target/release/axiom.exe target/LoftCheck
```

### Edits, regressions and distribution

[Kernel checks](crates/axiom-csg/tests/paths.rs) exercised a rotated irregular loft, material labels and a concave root. [Language tests](crates/axiom-language/tests/surface_blends.rs) compared edits with fresh evaluation, rejected invalid batches and restored history. A 4 mm foot fit on 4.5 mm of support and failed at 3.5 mm. The CLI separately returned `OPERATION` and created no output file for an opening reaching the shoulder, insufficient support at the foot, unequal closed seam radii and a folded strip.

Formatting, strict Clippy, 493 locked tests per profile and the locked release build of all binaries and examples passed on Windows GNU. Cargo used a temporary second drive with incremental builds and debug-profile symbols disabled. The table at 2 m, chair and atelier at −74° converged with all 10, 120 and 946 contact pairs covered respectively. Maximum hard translation error was 5.56 × 10⁻¹⁷ m or less and rotation error was zero. The stdio benchmark completed 14 calls. Independent readers verified 25 Studio GLB/OBJ pairs covering 182 objects and a separate 5,440-triangle mug. The 320 × 196 atelier PNG with four samples and seed 27 matched dev.5 exactly.

GPU comparison passed at 386 × 254 on an NVIDIA GeForce RTX 3080 Ti using Vulkan. Setup took 0.242–0.317 s across eight diagnostic passes. The 640 × 480 orbit used 0.258 s for setup and 1.944 s for 120 frames.

The workspace CLI matched the full Studio test binary's engine byte for byte. Both package hashes matched the manifest. All 89 files matched across staging, portable ZIP and administrative MSI extraction. The extracted CLI reproduced the three example STLs byte for byte. The [shipping app checks](studio/tests/InstalledGuide.cs) passed startup, guided editing, live dimensions, stock repair, side pad and undo. Installation, upgrades, other platforms, slicing and physical printing remain untested for this preview.

## v0.3.0-dev.5 · Interconnected variable fillets on Windows x64

[Studio](studio/tests/RimTests.cs) exercised tapered three-way junctions, variable miters, a closed L-shaped rim, an isolated inside turn and a rotated blank. The 872 full-suite assertions include two new library entries and 50 rim checks. The focused suite repeated all 50 checks using the final release CLI after formatting. All 18 focused artifacts matched the full run, including source programs, the viewport capture, five STLs and four GLB/OBJ pairs. Three earlier sketch programs and six STLs also matched dev.4.

The rectangular stock edit changed width from 112 to 118 mm and depth from 20 to 26 mm. The selected rim followed both changes. Undo and redo restored the exact source. Tests rejected a negative foot, a discontinuity at the closed seam, overlapping uprights and a bore that ran into the fillet. The CLI also returned an `OPERATION` diagnostic with no STL when the radius reached an opening. A separate blind pocket retained its floor. [Rust tests](crates/axiom-csg/tests/rim.rs) cover material preservation on the retained cuts, a non-square run with three sides and a rotated reflex corner. [Language tests](crates/axiom-language/tests/rim.rs) compare edited geometry with fresh evaluation and verify batch rollback and history.

### Exported sections

[Blender 4.5.3 LTS](studio/tests/verify-rims.py) imported five binary STLs without mesh repair. All passed facet counts, manifold vertices and edges, orientation, Euler characteristic and positive signed volume. The dimensions below are in millimetres. The first 3,324 ray checks include both sides of joined fillets, each upright of a six-edge rim, locations on the miter, the original bores and the rotated extent along all three axes.

| Part | Triangles | Volume in mm³ | Through holes |
|---|---:|---:|---:|
| [Branch plate](examples/branch-plate.ax) | 6,830 | 126,367.89549 | 2 |
| Same rim with a miter | 4,032 | 126,685.10763 | 2 |
| Inside turn only | 7,226 | 109,850.26697 | 3 |
| [Elbow plate](examples/elbow-plate.ax) | 22,760 | 107,783.45377 | 3 |
| Rotated four-edge rim | 14,510 | 75,810.10069 | 0 |

At each 45° bisector, divide the signed displacement from the sharp edge by √2 − 1. Reverse the sign for the inside upright. Sample 257 positions per span, moving each endpoint 0.001% of the length inward. The worst radius errors were 0.002841 mm across 1,028 side probes and 0.004263 mm across 2,056 upright probes. Another 210 height probes covered seven meridians and five angles on each of the six junctions. Their largest absolute height error was 0.00000877 mm. Those angles and the bisectors coincide with angular tessellation stations.

An additional 864 probes on the final Elbow plate used half-steps between the angular stations in both directions, 12 × 12 rays per corner. The largest absolute distance from the ideal point to the triangular surface along its intended normal was 0.008028 mm. This measures local surface displacement, a different quantity from the recovered radius. The total of 4,188 checks does not bound the entire surface or predict printing accuracy.

To repeat, use a full release CLI and a fresh output directory.

```powershell
./studio/build.ps1 -Test -Output target/RimCheck
& './target/RimCheck/Axiom Studio.exe' --rims
blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python studio/tests/verify-rims.py -- target/RimCheck/checks
```

### Build and package checks

Formatting, Clippy with warnings denied, 487 debug tests, 487 release tests and the locked release bins and examples passed on Windows GNU. Cargo used a temporary second drive with incremental compilation and debug-profile symbols disabled. The table at 2 m, chair and atelier at −74° covered all 10, 120 and 946 contact pairs. The maximum hard translation residual was below 5.56 × 10⁻¹⁷ m. The rotation residual was zero. Stdio completed 14 calls. Independent readers accepted all 22 Studio GLB and OBJ pairs and the 5,440-triangle mug. The 320 × 196 atelier PNG at four samples and seed 27 matched dev.4 byte for byte.

GPU comparison passed at 386 × 254 on a GeForce RTX 3080 Ti using Vulkan. Setup took 0.290–0.369 s across diagnostic passes. The 640 × 480 orbit used 0.382 s of setup and 1.950 s for 120 frames.

The first packages used the pre-format workspace build. Packaging was repeated with the final workspace CLI. Both final hashes matched their manifest. All 86 files matched between staging, ZIP and administrative MSI extraction. The packaged CLI reproduced the branch and elbow STLs byte for byte. Their intersection screens completed without suspect pairs. The [shipping application test](studio/tests/InstalledGuide.cs) passed the guide, live dimension, repair, side pad and undo checks from the extraction. No installation, upgrade, physical print or slicing was performed.

## v0.3.0-dev.4 · Curve and blend checks on Windows x64

The full Studio suite passed 820 assertions including all 52 [curve checks](studio/tests/CurveTests.cs). The focused run and full suite produced identical programs and STL bytes for Flow plate, the mitered pair and Variable fillet. The compound-rotation rim STL matched too. Editing the stock height and width preserved the connected run. Tests exercised a closed seam, chamfers, undo and redo, a rejected junction, a rejected radius budget, malformed history, handles, a major arc, matching cubic derivatives and a self-crossing profile.

The editor identified conflicting 32 and 41 mm dimensions as R1 and R3. Tests also distinguished reversed references, a redundant distance, fixed-point and alignment conflicts and an inconsistent diagonal. Removing the diagonal in a trial solved the remaining equations. The original sketch was unchanged. This tests these particular conflicts and the local solve.

### Independent measurements

[Blender 4.5.3 LTS](studio/tests/verify-curves.py) imported binary STLs as millimetres with mesh repair disabled. All three meshes passed vertex and edge manifold checks, contiguous winding, Euler characteristic, positive volume and facet count. The 164 surface probes included both sides of the curved opening, the bore entrances, 60 points around the rounded junctions and a miter. The five previous [picked-edge fixtures](studio/tests/verify-angled.py) also passed all 22 directional probes.

| Fixture | Triangles | Volume in mm³ | Geometry checked |
|---|---:|---:|---|
| [Flow plate](examples/flow-plate.ax) | 3,092 | 73,691.60129 | 112 × 58 × 14 mm, two cubic spans, two arcs, two bores, R6 rim and four R11 uprights |
| Mitered pair | 84 | 90,034.60553 | R5 on two sides and an untouched opposite corner |
| [Variable fillet](examples/variable-fillet.ax) | 3,564 | 90,470.70139 | 2 → 6 → 3 mm along a 112 mm edge |

A separate 257-position run measured the variable radius on both revisions with the same 45° bisector ray. The end probes moved 0.001% of the length inward. Dividing the distance from the original sharp corner by √2 − 1 recovers the radius of a tangent quarter circle. The test compares that estimate with the requested piecewise cubic law.

| Resolution | Triangles | Volume in mm³ | Max error over 257 positions | Max error at section positions |
|---|---:|---:|---:|---:|
| Initial 17 sections, 12 quarter-arc steps | 540 | 90,467.87962 | 0.041020 mm | 0.00003384 mm |
| Selected 65 sections, 24 quarter-arc steps | 3,564 | 90,470.70139 | 0.002835 mm | 0.00001234 mm |

These are sampled errors for this part in this direction. The 0.005 mm interval criterion bounds linear interpolation of the scalar radius. It does not bound angular tessellation, all surface distances or manufacturing variation. The initial run remains separate from the final acceptance check.

Independent readers confirmed directed edge pairing and rounded corners on all 18 Studio GLB and OBJ pairs and the 5,440-triangle mug. The packaged CLI reproduced both example STLs byte for byte. The staged application, portable ZIP and Windows Installer administrative extraction matched across all 84 files. Both package hashes matched their manifest. The [application driver](studio/tests/InstalledGuide.cs) exercised the shipping guide, cut repair, side pad and undo from that extraction. Installation, upgrade, slicing and printing remain untested.

To repeat the selected measurements, build the full release CLI, then use a fresh test folder.

```powershell
./studio/build.ps1 -Test -Output target/CurveCheck
& './target/CurveCheck/Axiom Studio.exe' --curves
blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python studio/tests/verify-curves.py -- target/CurveCheck/checks
```

### Workspace checks

Formatting, Clippy with warnings denied, all 480 tests in each of debug and release and the locked release binaries and examples passed with Windows GNU. Cargo used a temporary second drive with incremental compilation and debug-profile symbols disabled. Table at 2 m, chair and atelier at −74° covered 10, 120 and 946 contact pairs respectively. The largest hard translation residual was below 5.56 × 10⁻¹⁷ m and the rotation residual was zero. Stdio completed 14 calls. The seed 27 atelier PNG at 320 × 196 and four samples matched dev.3 byte for byte.

GPU comparison passed at 386 × 254 on a GeForce RTX 3080 Ti using Vulkan. Diagnostic pass setup took 0.275–0.392 s. The 640 × 480 orbit took 0.380 s for setup and 1.953 s for 120 frames. These local checks do not establish performance on other systems.

## v0.3.0-dev.3 · Picked geometry on Windows x64

The full WPF run passed 763 assertions including the new [angled bracket](examples/angled-bracket.ax). After final toolbar and circular edge selection changes, the focused runs passed 68 [advanced checks](studio/tests/AdvancedTests.cs), 72 earlier feature checks, 32 sketch checks and 41 editing checks. These groups overlap the full suite. The final edge dialog rejected a negative size and applied a 1.5 mm chamfer. The constraint editor changed an 80 mm distance to 82 mm. An extra parallel rule left the measured degrees of freedom at zero. A conflicting dimension preserved the coordinates and the prior rule list.

The inclined wall, pad and bore followed a signed-angle edit from 70° to 60°. A height change from 20 to 26 mm moved both centers to 13 mm and the finished edge to 26 mm. Undo restored the original program. Tests also covered a stock block rotated 19°, 28° and −13° about X, Y and Z, a concave pocket, an internal bore and a tapered circular rim. The first rotated bore chamfer produced a triangle that collapsed at STL precision. Extending the terminal chords past contact resolved the failure. The exporter's precision check remains enabled.

The [independent Blender 4.5.3 reader](studio/tests/verify-angled.py) checked manifold vertices, paired edges, winding, Euler characteristic, signed volume and facet count on five native STL imports. All 22 directional probes passed. Probe tolerances were 0.006 to 0.009 mm. These tolerances describe the checks on this geometry.

| Fixture | Triangles | Volume in mm³ | Checked section |
|---|---:|---:|---|
| Angled bracket | 830 | 60,559.48810 | 7 mm pad, 11 mm bore depth, 3 mm fillet through the leaning end |
| Tilted block | 592 | 113,342.02900 | Through bore and 1 mm chamfer |
| Rounded bore | 2,896 | 113,351.62689 | Through bore and 0.7 mm entry fillet |
| Boss | 2,702 | 51,568.38375 | 2 mm concave root fillet |
| Taper | 384 | 31,849.08218 | 2 mm setback against a conical wall |

Both independent readers accepted 15 Studio GLB and OBJ pairs and the 5,440-triangle mug. Seven STLs and the bracket source matched between the full and final focused runs. The 41,584-byte bracket STL matched the packaged CLI output. Its reported maximum position error was below 1.93 × 10⁻⁹ m. Both package hashes matched the manifest and all 82 staged files matched the ZIP and administratively extracted MSI. The [shipping application driver](studio/tests/InstalledGuide.cs) passed guide, sketch, repair, side pad and undo checks. No install, uninstall, upgrade, slicing or physical print was performed.

To repeat the five STL imports, use a fresh test folder following the [build instructions](CONTRIBUTING.md).

```powershell
./studio/build.ps1 -Test -Output target/AngleCheck
& './target/AngleCheck/Axiom Studio.exe' --advanced
blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python studio/tests/verify-angled.py -- target/AngleCheck/checks
```

Formatting, Clippy with warnings denied, 480 debug tests, 480 release tests and the locked release binaries and examples passed on Windows GNU. Cargo used a temporary build directory on a second local drive, disabled incremental compilation and omitted debug symbols from the debug profile. Table at 2 m, chair and atelier at −74° covered all 10, 120 and 946 contact pairs. Maximum hard translation residual was below 5.56 × 10⁻¹⁷ m and maximum rotation residual was zero. The stdio exchange completed 14 calls. The four-sample 320 × 196 atelier PNG at seed 27 matched the dev.2 output byte for byte.

The NVIDIA GeForce RTX 3080 Ti Vulkan comparison passed at 386 × 254. Setup for the eight diagnostic passes ranged from 0.247 to 0.290 s. The 640 × 480 orbit recorded 0.261 s setup and 1.941 s for 120 frames. These are single-machine checks.

## v0.3.0-dev.2 · Side sketches on Windows x64

The [Studio suite](studio/tests/Smoke.cs) passed 697 assertions, including 72 [feature checks](studio/tests/FeatureTests.cs). It picked each of the six faces on offset stock, built a raised pad, picked its end, cut through the stack and checked undo. Other cases covered dependent edits, corner and entry treatments, clearance failures, contradictory constraints, hand-edited source and reopening the [seven-feature block](examples/mounting-block.ax). Increasing the base height to 28 mm raised the top to 43 mm and moved the front slot center to 14 mm. Changing the lower boss center from −20 to −16 mm moved the attached bore with it. A failed fillet kept both the source and undo depth unchanged.

The unsigned ZIP, administratively extracted MSI and staging directory matched across 81 files. Both SHA-256 sums matched the manifest. Windows Installer reported the preview product, version 0.3.0, a per-user shortcut and the embedded MIT license. The [offscreen driver](studio/tests/InstalledGuide.cs) exercised the extracted application, including the guided project, stock repair and a centered side pad with filleted corners and a chamfered rim. This did not exercise installation, upgrade or uninstall.

Independent GLB and OBJ readers accepted 13 Studio pairs and the 5,440-triangle mug. The block had 4,486 triangles, paired directed edges and Euler characteristic −2. Studio and the packaged CLI produced identical 224,384-byte binary STL files. The reported maximum position error was 2.05 × 10⁻⁹ m or less. In Blender 4.5.3 LTS the [block check](studio/tests/verify-block.py) found a closed 100 × 68 × 39 mm mesh with volume 145,654.45845 mm³. All 13 probes passed, including the slot, blind port and normals on both edge treatments. The earlier plate also passed its import check at 100 × 52 × 8 mm with a 5 mm pocket floor. These are mesh checks. Slicing and physical printing remain untested.

```sh
cargo run --locked --release -- export examples/mounting-block.ax --out target/new-block.stl --json
blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python studio/tests/verify-block.py -- target/new-block.stl
```

The Windows GNU workspace passed formatting, Clippy with warnings denied, 480 tests per profile in debug and release, and the locked release build with binaries and examples. Table at 2 m, chair and atelier at −74° reported complete coverage of 10, 120 and 946 contact pairs. Maximum hard translation residual was below 5.56 × 10⁻¹⁷ m and maximum rotation residual was zero. The stdio exchange completed 14 calls. The 320 × 196 atelier PNG with four samples and seed 27 matched the dev.1 file byte for byte.

On an NVIDIA GeForce RTX 3080 Ti using Vulkan, the 386 × 254 comparison passed its tolerances with setup times of 0.281–0.417 s. The 640 × 480 orbit reported 0.328 s setup and 1.949 s for 120 frames. These timings describe one local run.

## v0.3.0-dev.1 · Local Windows preview

The Windows x64 GNU workspace passed formatting, Clippy with warnings denied, 480 debug tests, 480 release tests and the locked release build including examples. A concurrent invocation held the CLI executable open during the first optimized build. Rerunning after it exited completed successfully. Table at 2 m, chair and atelier at −74° had complete contact queries for 10, 120 and 946 pairs. Maximum hard translation residual was 5.56 × 10⁻¹⁷ m or less. Maximum rotation residual was zero. The stdio benchmark completed 14 calls.

The WPF suite passed 623 assertions, including 31 [sketch tests](studio/tests/SketchTests.cs). The [production driver](studio/tests/InstalledGuide.cs) exercised the bearing mount and the new extrusion and cut dialogs offscreen. With a 3 mm margin and 10 mm hole centered 45 mm from the origin, repair expanded the default width from 96 to 106 mm. A single undo restored the original width and removed the cut. In the [second example](docs/gallery/sketch-repair.png), two 10 mm holes centered 80 mm apart and a 5 mm margin required a 100 mm plate. All 80 files matched between administrative extraction of the preview MSI and the ZIP. This check did not change the user's installed applications.

Independent GLB and OBJ readers accepted all 12 Studio pairs and the 5,440-triangle mug. Studio, the packaged CLI and the final CLI emitted byte-identical binary STL for [the plate](examples/plate-sketch.ax). It contains 804 triangles and 40,284 bytes, with a maximum vertex rounding error of 1.81 × 10⁻⁹ m or less. The [Blender reader](studio/tests/verify-plate.py) in Blender 4.5.3 LTS found consistent winding and manifold edges, dimensions of 100 × 52 × 8 mm and a signed volume of 37,608.25991 mm³. Both bores were clear and the pocket floor was 5 mm above the bottom. The volume comparison uses 96 facets per bore. No slicing or physical print was measured.

```sh
cargo run --locked --release -- export examples/plate-sketch.ax --out target/new-plate.stl --json
blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python studio/tests/verify-plate.py -- target/new-plate.stl
```

The 320 × 196 CPU Atelier PNG at four samples and seed 27 matched v0.2.0 byte for byte. On an NVIDIA GeForce RTX 3080 Ti with Vulkan the 386 × 254 GPU comparison passed tolerance. Setup ranged from 0.272 to 0.412 s across its passes. The 640 × 480 preview orbit reported 0.286 s of setup and 1.953 s for 120 frames. These are local single-run checks.

## v0.2.0

The local Windows x64 Studio suite passed 591 assertions, including 41 focused editing checks. The production executable from the MSI extraction also completed the guided project through its WPF controls, both with and without the example files. Independent GLB and OBJ readers accepted 11 export pairs. The mount and bushing retained 1,080 and 1,120 triangles respectively. Their maximum position difference was 1.88 × 10⁻⁹ m.

The regression tests include a 10 mm boss radius with a 12 mm bore. The old guide accepted a complete pair query despite a 14 mm gap between two closed meshes. The guide now checks both the returned contact evidence and the part heights. An 18 mm bore that clips the collar and an 82 mm plate that opens the bolt holes into the edges are also rejected by the lesson. These checks apply to the built-in exercise. They do not establish a general manufacturing tolerance.

The [native workflow](.github/workflows/native.yml) tests stable Rust on three operating systems. The Windows job verifies the installed files against the portable ZIP, checks the Start menu target, loads the installed application entry point, edits the model, cuts the bore, checks contact, undoes both edits and removes the application. This automated walkthrough does not exercise the interactive installation wizard.

## Studio preview 0.2.0-dev.1

Local Windows x64 GNU checks passed for the debug and release Rust suites (478 each) and the offscreen WPF suite (578 assertions). The mounting exercise covers the live draft, stale result rejection, failed rebuild, undo, redo, closure, contact coverage and saved program. Independent readers checked 11 pairs of GLB and OBJ files. The two pieces in the mounting example had 1,080 and 1,120 triangles. The maximum position difference after conversion was 1.88 × 10⁻⁹ m.

The table, chair and edited lamps reported complete coverage of 10, 120 and 946 pairs respectively. Translation residuals were at most 5.56 × 10⁻¹⁷ m and rotation residuals were zero. The 320 × 196 lamp PNG with 4 samples and seed 27 matched the prior local file byte for byte. The local MCP exchange completed 14 calls.

The 386 × 254 comparison passed on the NVIDIA GeForce RTX 3080 Ti with Vulkan. The first diagnostic measured 0.269 s for setup and 0.0084 s for the frame. A separate 640 × 480 Atelier window completed 120 frames in 1.953 s. No cross-machine performance claim is implied.

## Original v0.1.0-alpha measurements

Windows x86-64 GNU, stable Rust. This is a local release check. Hosted CI and other operating systems have not been verified for this tag. Timings depend on the machine and driver.

| Check | Local result |
|---|---|
| Workspace tests on the staged source tree | 477 passed in debug and 477 in release |
| Formatting and Clippy | Passed with warnings denied |
| Axiom Studio | 550 assertions and 10 exported mesh pairs checked |
| Local MCP exchange | 14 requests, including the intentional invalid edit |
| Mug | Independent GLB and OBJ verification, maximum position difference 4.47 × 10⁻⁹ m |
| Motion | Meridian clear, Shuttle strike at 1 s, raised stop clear |

## Assembly checks

The contact query was complete on all three inputs. Maximum translation residual was below 5.56 × 10⁻¹⁷ m and the maximum reported rotation residual was zero. The three solves covered 10 pairs for the table, 120 for the chair and 946 for the lamps.

```sh
cargo run --locked --release -- solve examples/table.ax --set width=2m --contacts
cargo run --locked --release -- solve examples/chair.ax --contacts
cargo run --locked --release -- solve examples/atelier.ax --set sea__bend=-74deg --contacts
cargo run --locked --release -- render examples/atelier.ax --width 320 --height 196 --samples 4 --seed 27 --out target/atelier-check.png
```

The seeded PNG and mug OBJ reproduced the previous local output byte for byte. The GLB generator version changed to 0.1.0-alpha. The remaining JSON fields and binary mesh payload were identical.

## Desktop checks

The local release build used an NVIDIA GeForce RTX 3080 Ti with Vulkan. Setup and render time are recorded separately.

| Check | Surface | Setup | Work after setup |
|---|---:|---:|---:|
| Image comparison | 386 × 254 | 0.378 s | 0.011 s |
| Motion frames | 384 × 432 | 0.365 s | 0.043 s |
| 120-frame orbit | 640 × 480 | 0.391 s | 1.952 s |

The GPU comparison passed its tolerance. Repeated CPU motion frames matched in raw pixels and encoded PNGs. Refitting and rebuilding geometry yielded no different GPU pixels in the tested frames.

After the [workspace build](README.md#build-from-source), run the following from the root. Use the appropriate executable suffix on Windows.

```sh
target/release/examples/session_bench target/release/axiom
target/release/examples/compare
target/release/examples/motion_frames
target/release/axiom preview examples/atelier.ax --frames 120
node benchmarks/motion/dynamics.mjs
```

## Where the engineering model failed

A development study used [TU Darmstadt rotor measurements](https://doi.org/10.48328/tudatalib-615) by Jungblut, Haas, Rinderknecht and TU Darmstadt, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). We converted encoder-synchronized displacement into complex shaft-order peaks. Three calibration run-ups at 25 rpm/s were compared with three separate recordings at 5 rpm/s. Controller metadata also changed.

The model with two coherent modes and a quadratic background gave 36.23% amplitude WAPE and 16.85° mean absolute phase error on 480 correlated comparisons. Interpolating calibration vectors gave 45.57% vector error against 45.64% for the model. Ten observed curves had interior maxima. All twelve forecasts peaked at the upper edge of the sampled range. No independent weight remounts were established. This is historical research evidence, separate from the release software tests.
