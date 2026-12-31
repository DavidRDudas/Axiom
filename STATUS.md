# Release status

## v0.3.0 · Stable

[Axiom v0.3.0](https://github.com/DavidRDudas/Axiom/releases/tag/v0.3.0) adds planar sketches, feature history, editable extrusions, sketch constraints, variable-radius fillets and STL export. See the [release notes](docs/release-v0.3.0.md) for installation and examples. The unsigned Windows x64 MSI upgrades stable v0.2.0 in place. Preview remains a separate installation.

The [local stable build](BENCHMARKS.md#v030--stable-build-checks) passed 500 Rust tests in both debug and release, 960 Studio assertions and the 18 original v0.2.0 projects. Studio's 22 STLs and 29 OBJs matched RC.1. All 27 GLBs matched after accounting for the generator version. The release and candidate use the same geometry code.

The [native workflow](https://github.com/DavidRDudas/Axiom/actions/workflows/native.yml?query=branch%3Amain) runs Linux, macOS and Windows. Windows verifies the published v0.2.0 MSI by SHA-256, installs it, upgrades it with the new stable MSI, checks both product registrations, edits a saved project and verifies its hash after uninstall. The release uses the MSI, portable ZIP and checksum manifest tested together by the Windows runner.

**Next measurement.** Print the wheel and fin with recorded orientation and bed adhesion settings. Compare measured sections against the source profiles and the sliced contours. The current [offline checks](BENCHMARKS.md#offline-layer-checks-on-the-candidate) cannot establish physical tolerances. PrusaSlicer warned of low bed adhesion on the upright fin. The sampled blends retain measurable normal changes.

## v0.3.0-rc.1 · Release candidate

[Spiral fin](examples/spiral-fin.ax) rounds a 65° twisted loft with unevenly spaced flank samples. In [Studio](studio/README.md#spiral-fin), edit the middle radius from 6 to 4 mm, try an oversized 10 mm edit, then undo and redo. The engine recovers transverse sections through irregular triangles and joins them to the original outer edges. It needs an unambiguous crease, an ordered far boundary and one material per flank. Rebuilding can move interior samples. Holes, forks and section reversals remain outside this fit.

[Measured on Windows](BENCHMARKS.md#spiral-fin), the engine accepted eight valid lofts and rejected four crossing inputs without an STL. The largest contact normal change was 0.534° on the 65° example. On the wheel it dropped from 0.961° to 0.176° at the cost of 34.9% more triangles and a small increase in peak 3D vertex error. These are sampled checks of faceted surfaces. Exact tangent continuity remains unproven.

Both locked profiles passed 500 Rust tests each. Studio passed 960 assertions. All 91 files matched between staging, portable ZIP and both extracted MSI payloads. The extracted app passed the first project and sketch checks. [Two slicers](BENCHMARKS.md#offline-layer-checks-on-the-candidate) passed 2,084 offline layer comparisons. PrusaSlicer warned about low bed adhesion on the upright fin. There is no physical print result.

The [hosted RC.1 run](https://github.com/DavidRDudas/Axiom/actions/runs/53048418613) passed 500 Rust tests on each of Linux, macOS and Windows, plus 960 Studio assertions on Windows. The disposable Windows job installed and removed Preview alongside v0.2.0, then rehearsed the stable upgrade using a separate test MSI with the candidate payload. The saved project survived removal.

## v0.3.0-beta.2 · Public testing

[Contour wheel](examples/contour-wheel.ax) carries a 2 → 6 → 2 mm fillet across multiple curved rows on both sides of a sharp rim. [Studio](studio/README.md#fillets-across-curved-supports) can edit the midpoint to 4 mm, undo it and reject a 10 mm runout without changing history. The [construction](crates/axiom-csg/src/rim/path/bands.rs) needs aligned rows and compatible planar sections. Irregular triangulations, twists and forks along curved creases remain outside its scope.

[Measurements](BENCHMARKS.md#contour-wheel) on Windows found paired edges throughout the exported wheel, a maximum normal jump of 0.970° across sections and 0.961° at the contacts. The largest sampled between-section error was 0.00182 mm. Coarse 48-panel stock still reached 3.83° on the flanks. There is no global tangent continuity guarantee. PrusaSlicer and OrcaSlicer passed 1,124 offline layer checks across four examples and a shifted bracket repeat. Physical print accuracy remains unknown.

The local locked builds, formatting, Clippy, 497 Rust tests in each profile and 942 Studio assertions passed. The original 18 v0.2.0 examples evaluated with matching topology and outcomes. All 90 files matched between staging, ZIP and the extracted MSI. The extracted app passed its guide and sketch dialogs. The [beta.2 release](https://github.com/DavidRDudas/Axiom/releases/tag/v0.3.0-beta.2) provides the unsigned Windows packages and checksums. The stable release remains [v0.2.0](https://github.com/DavidRDudas/Axiom/releases/tag/v0.2.0).

The [native workflow](.github/workflows/native.yml) checks seven STL exports and the wheel seam on Linux, macOS and Windows. The [Windows test](studio/tests/installer.ps1) installs the preview alongside the published v0.2.0 MSI, checks both installations and verifies that a saved project survives removal. See [the workflow runs](https://github.com/DavidRDudas/Axiom/actions/workflows/native.yml?query=branch%3Av0.3-dev) for results. Next, reproduce issues reported with beta.2 and test the in-place upgrade from v0.2.0 using a stable-channel candidate on a disposable Windows runner.

## v0.3.0-beta.1 · Public testing

The [beta](https://github.com/DavidRDudas/Axiom/releases/tag/v0.3.0-beta.1) brings editable sketches, pads and cuts on planar faces, connected variable fillets, repair suggestions and millimetre STL export to Studio Preview. The stable release remains v0.2.0. Use the [beta guide](studio/README.md) and test with copies of your projects. Preview installers have a separate identity from stable Studio. The version parser accepts numbered betas and keeps their MSI product version at 0.3.0. Remove an earlier 0.3.0 preview before installing this one.

The [verification history](BENCHMARKS.md) records the local geometry measurements on dev.6. For beta checks see [Native tests](https://github.com/DavidRDudas/Axiom/actions/workflows/native.yml?query=branch%3Av0.3-dev) and the release notes. [Limits](KNOWN_LIMITATIONS.md) include the finite width of curved support strips, planar branch terminations and unverified print accuracy. Next, check sliced sections against the original dimensions and investigate issues reported with reproducible models.

## v0.3.0-dev.6 · Local preview

[Follow curve](studio/README.md#following-a-curve) traces an open or closed sharp crease on a tessellated solid. The [swept rail](examples/swept-rail.ax) uses a 2 → 7 → 3 mm radius along a spatial path. The [flange](examples/curved-flange.ax) closes at 2 mm. The [window housing](examples/window-housing.ax) has a through tunnel, three branches that reach a shelf and one shorter branch that stops at a window roof. A failed edit preserves the previous solid and history.

[Windows verification](BENCHMARKS.md) passed 925 Studio assertions, 493 Rust tests per profile and 25 GLB/OBJ pairs. Independent Blender measurements covered the three example STLs and 18 more lofts. Sampled radius discrepancies peaked at 0.000012 mm for the rail, 0.000023 mm for the irregular lofts and 0.004260 mm for the housing uprights. Between flange stations the surface departed from the ideal circular reference by up to 0.026771 mm. All 89 packaged files matched across staging, ZIP and extracted MSI. The unsigned preview ran from extraction. Installation, upgrades, other platforms and physical prints remain unverified. The public release remains v0.2.0.

[Current limits](KNOWN_LIMITATIONS.md) include a single identifiable crease, local room on both curved faces and planar ends on open paths. Upright branches still need perpendicular planar walls and a common flat support. Next, trim across multiple rows of surface triangles and measure both contact curves and the intervening surface against an independently sampled reference.

## v0.3.0-dev.5 · Local preview

[Branch plate](examples/branch-plate.ax) joins two variable fillets to a tapered upright. [Elbow plate](examples/elbow-plate.ax) closes a six-edge run through five outside turns and one inside turn while preserving three bores. [Studio](studio/README.md#branches-and-inside-turns) and the [language](docs/language.md#variable-rim-blends) use one indexed surface at each junction. An invalid finish leaves the earlier solid intact.

[Windows verification](BENCHMARKS.md) passed 872 Studio assertions, 487 Rust tests in each profile, 22 GLB/OBJ pairs and 4,188 Blender rays on five STLs. Sampled radius errors peaked at 0.002841 mm along sides and 0.004263 mm along uprights. An additional check between angular stations measured up to 0.008028 mm of normal surface deviation. The final unsigned MSI and ZIP matched across 86 files. The extracted application passed guide and sketch tests. Installation, upgrades, other systems, slicing and printing remain unverified for this build. The public release remains v0.2.0.

The [new operation](KNOWN_LIMITATIONS.md) needs one prismatic exterior and uninterrupted walls. Each branch joins two sides and their upright. Rounding an inside upright can fill the original notch. The samples give no global deviation bound or wall thickness guarantee. Next, terminate one branch against a side shelf and confirm that the remaining branches, openings and neighboring faces stay unchanged.

## v0.3.0-dev.4 · Local preview

[Flow plate](examples/flow-plate.ax) combines an editable window of circular arcs and cubic Bézier spans, two chamfered bores and a four-edge fillet. Studio also supports connected miters, full-depth rounded junctions and a [single straight fillet with three radius stations](examples/variable-fillet.ax). The [sketch editor](studio/README.md#diagnose-a-sketch) flags redundant rules, names direct contradictions and tries bounded single-rule omissions after a failed solve. It preserves the existing model when an edit fails.

[Windows verification](BENCHMARKS.md) passed 820 Studio assertions and 480 Rust tests in each profile. The maximum radius discrepancy was 0.00284 mm across 257 positions on the example. The unsigned MSI and ZIP matched across 84 files. The extracted app passed its guide and sketch checks. Installation, upgrades, other platforms, slicing and physical prints remain unverified for this build. The public release remains v0.2.0.

The [limits](KNOWN_LIMITATIONS.md) include sampled curves, chord-based relations and a local diagnosis that can leave conflicts unresolved. Connected runs require convex supporting caps and perpendicular walls. Next, vary the radius across two adjacent edges, check both transverse sections at their junction and reject a transition that would reach a neighboring hole.

## v0.3.0-dev.3 · Local preview

[Studio Preview](studio/README.md#angled-faces-and-edge-selection) sketches on planar faces in any orientation, including the walls of a polygon, the end of an oblique pad and a rotated single-solid program. The [angled bracket](examples/angled-bracket.ax) combines driving dimensions and a signed angle with an attached boss, blind bore and selected-edge fillet. Changing the wall from 70° to 60° reoriented the pad and bore. Raising the base from 20 to 26 mm moved the boss center from 10 to 13 mm and carried the finished edge with the top. A 5 mm base and an excessive radius were rejected without changing history.

[Windows checks](BENCHMARKS.md) covered 480 Rust tests in each profile, 763 full-suite Studio assertions, 68 final focused advanced checks and 22 independent Blender probes on five STLs. The unsigned MSI and ZIP matched across 82 files. The shipping application ran from an administrative extraction. Installation, upgrades, hosted tests on other systems, slicing and printing remain unverified. The public release remains v0.2.0.

Edge tools work on individual straight boundaries and regular circular rims or roots. Junctions between several blends and free-form splines remain open. The constraint solver is local and a changed face can lose its attachment. Next, trim two adjacent fillets at their shared vertex and verify both tangencies and the corner section after STL conversion.

## v0.3.0-dev.2 · Local preview

[Studio Preview](studio/README.md#side-faces-and-stacked-extrusions) can sketch on all six flat faces of a rectangular base and attach pads and cuts to previous pad ends. The [mounting block](examples/mounting-block.ax) combines seven editable features. Raising the base from 24 to 28 mm moves the slot center from 12 to 14 mm and the top from 39 to 43 mm. Corner and rim fillets, chamfers, centered profiles, equal rectangle sides and fixed or aligned polygon points survive a save and reopen.

[Windows verification](BENCHMARKS.md) covered 697 Studio assertions, 480 Rust tests in each profile, the packaged UI walkthrough, matching ZIP and MSI payloads, and a closed 100 × 68 × 39 mm STL in Blender. The preview is unsigned. The MSI was extracted for testing. A fresh install, upgrade from dev.1, hosted cross-platform run, slicing and physical print remain unverified. The public release remains v0.2.0.

Side sketches require rectangular stock and blends are limited to profile corners and supported rims. Next, attach a sketch to a straight wall of a polygonal base, then test its local axes and clearance after moving either endpoint and after undo.

## v0.3.0-dev.1 · Local preview

[Studio Preview](studio/README.md#from-sketch-to-stl) can start with a rectangle, circle or closed polygon, extrude it and place circular or rectangular cuts from either end face. Feature history survives reopening an unmodified generated program. The [mounting plate](examples/plate-sketch.ax) demonstrates two through holes and one pocket. A proposed repair expands rectangular or round stock to maintain the requested edge margin. Applying the repair and cut creates one undo step.

The [local checks](BENCHMARKS.md) cover 480 Rust tests in each profile, 623 Studio assertions, both packaged walkthroughs, independent Blender import, GLB and OBJ comparison and MSI extraction. A clean Windows install and uninstall, a new hosted cross-platform run and a physical print remain unverified for this preview. The public release is still v0.2.0.

Side faces can be measured. Sketch cuts currently start on the original top or underside only. A sketch uses one base and up to 32 non-overlapping cuts. The edge check is a projected distance test. Next, compare the STL in two slicers with millimetres selected, check the pocket floor and bores layer by layer, and add side-face placement with a persistent local coordinate frame.

## v0.2.0 · Guided modeling

The [release](docs/release-v0.2.0.md) includes per-user Windows installation and a portable ZIP. The stable app and Studio Preview have separate shortcuts, registration and folders. The guided project now verifies support contact and part heights as well as mesh closure. Its built-in starting model is independent of the editable example file.

The production executable passed an offscreen walkthrough of editing, cutting, contact inspection and undo, including a run without the Examples directory. Both local packages produced the same 79 files. The [Windows workflow](.github/workflows/native.yml) also checks the shortcut, exercises the installed entry point and uninstalls on a clean hosted machine. See [verification history](BENCHMARKS.md) and [CI results](https://github.com/DavidRDudas/Axiom/actions/workflows/native.yml).

The Windows downloads are unsigned. GUI checks are automated and do not measure ease of use or certify physical designs. Next, test the first session with new users at different Windows display scales and check the accessibility of the dimension controls.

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
