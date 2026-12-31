# Axiom v0.3.0

**Sketch a part, edit its features and export a millimetre STL.** Version 0.3.0 adds 2D sketching, face selection, editable feature history and variable-radius fillets to Axiom Studio.

[![A 65° twisted fin with a rounded crest in Axiom Studio](gallery/spiral-fin.png)](../examples/spiral-fin.ax)

## Try it

- **Start with a plate.** In [Mounting plate](../studio/README.md#from-sketch-to-stl), change the extrusion height and watch the cuts rebuild. Apply the suggested margin repair and undo both edits together.
- **Sketch on a face.** Pick a planar face, including a tilted one. Add a pad or pocket. Try [arcs and splines](../studio/README.md#arcs-and-splines) and inspect conflicting constraints before applying a change.
- **Round a twisting crest.** Open **Example library → Spiral fin → 02 Curve fillet**. Change **Midpoint radius** from 6 to 4 mm. The end radii stay at 2 and 3 mm. The engine now follows irregular triangles on both curved sides.
- **Export for slicing.** Save an editable `.ax` copy. Choose **Export → 3D print** for a binary STL with Z up. Set the slicer to millimetres. PrusaSlicer flagged low adhesion on the upright fin. Check bed contact and layer previews before printing.

## Windows x64

- **[Windows installer](https://github.com/DavidRDudas/Axiom/releases/download/v0.3.0/AxiomStudio-v0.3.0-windows-x64.msi)** upgrades v0.2.0 in place. Close Studio first. Launch **Axiom Studio** from Start. **Axiom Studio Preview** remains a separate installation.
- **[Portable ZIP](https://github.com/DavidRDudas/Axiom/releases/download/v0.3.0/AxiomStudio-v0.3.0-windows-x64.zip)** opens without installation. Extract the entire ZIP to a fresh folder and run **Axiom Studio.exe** there.
- Both packages require .NET Framework 4.8 and are unsigned. Use `Get-FileHash` in PowerShell to compare your download with [SHA256SUMS.txt](https://github.com/DavidRDudas/Axiom/releases/download/v0.3.0/SHA256SUMS.txt).

Keep projects outside the installation folder and back them up before upgrading. On Linux and macOS, [build the CLI from source](../README.md#build-from-source).

## Surface quality and limits

The [Contour wheel](../examples/contour-wheel.ax) now shows a maximum measured contact normal change of 0.176°, down from 0.961° in beta.2. It uses 34.9% more triangles. Shared positions close seams. Faceting remains, particularly on coarse inputs. A rebuilt curved flank can move inside its retained boundary. See [measurements](../BENCHMARKS.md#spiral-fin) and [known limitations](../KNOWN_LIMITATIONS.md).

[Report a problem](https://github.com/DavidRDudas/Axiom/issues/new) with the build version, operating system, steps to reproduce, expected result and observed result. Include a minimal example only if it is safe to share publicly.
