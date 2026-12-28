**Build a bearing mount, change its dimensions and inspect a through-hole in Axiom Studio.** Version 0.2.0 adds a guided first project, live editing and a Windows installer.

![The editable bolt spacing on a bearing mount in Axiom Studio](https://raw.githubusercontent.com/DavidRDudas/Axiom/v0.2.0/docs/gallery/first-project.png)

## Get started

- **Windows x64 installer** — Download **AxiomStudio-v0.2.0-windows-x64.msi**, run it and open **Axiom Studio** from Start. It installs for your account and can coexist with Studio Preview.
- **Portable ZIP** — Extract **AxiomStudio-v0.2.0-windows-x64.zip** in full. Run **Axiom Studio.exe** from the extracted folder.
- **Linux and macOS** — [Build the command-line engine from source](https://github.com/DavidRDudas/Axiom/tree/v0.2.0#build-from-source). The desktop editor is Windows-only.

The Windows builds require .NET Framework 4.8 and are unsigned. **SHA256SUMS.txt** lists both downloads. In PowerShell, run `Get-FileHash .\AxiomStudio-v0.2.0-windows-x64.msi` and compare its SHA-256 with the MSI entry.

## Try the first project

1. Click **Bolt Spacing** in the viewport, enter **80** and press Enter.
2. Choose **Cut bore** to cut the collar and base together. Drag a property label to preview changes. Escape discards a draft.
3. Choose **Check model** to check both meshes and verify that the bushing touches the base. **Edit dimensions** points to a field to correct if the cut removes the support or collar lip.
4. Save the editable `.ax` project or export a GLB or OBJ.

The built-in lesson survives changes to the example file. The viewport also gains cursor-centered zoom, light and dark backgrounds, and shortcuts to duplicate and delete generated solids.

## Scope

Automated tests cover Windows, Linux and macOS. The Windows job installs Studio, compares the installed files with the ZIP, exercises the guide and uninstalls Studio. These are software checks. Manufacturing, mechanical prediction and inverse modeling remain experimental.

[Studio guide](https://github.com/DavidRDudas/Axiom/blob/v0.2.0/studio/README.md) · [Known limitations](https://github.com/DavidRDudas/Axiom/blob/v0.2.0/KNOWN_LIMITATIONS.md) · [Changes since the alpha](https://github.com/DavidRDudas/Axiom/compare/v0.1.0-alpha...v0.2.0)
