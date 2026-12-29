# Verification history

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
