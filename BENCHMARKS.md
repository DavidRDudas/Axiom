# Alpha verification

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
