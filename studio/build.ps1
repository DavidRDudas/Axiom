# Native, offline Windows desktop shell. Use the .NET Framework compiler bundled with Windows.
param([string]$Engine='target/release/axiom.exe',
      [ValidatePattern('^target/[a-zA-Z0-9_-]+(?:[.][a-zA-Z0-9_-]+)*$')][string]$Output='target/AxiomStudio',
      [switch]$Test,
      [string]$StagingRoot='')
$ErrorActionPreference='Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $framework="$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
    if (!(Test-Path -LiteralPath "$framework\csc.exe")) {throw 'Install the Windows .NET Framework 4.8 tools.'}
    if (!(Test-Path -LiteralPath $Engine)) {throw 'Build the full Windows CLI first.'}
    $destination=$Output
    if ($StagingRoot) {
        $stage=Get-Item -LiteralPath $StagingRoot
        if (!$stage.PSIsContainer -or $stage.PSProvider.Name -ne 'FileSystem') {throw 'Choose an existing staging directory.'}
        $destination=Join-Path $stage.FullName (Split-Path -Leaf $destination)
    }
    if (Test-Path -LiteralPath $destination) {throw 'Choose a fresh output directory.'}
    New-Item -ItemType Directory -Path $destination | Out-Null
    $flags=@('/nologo','/platform:x64','/optimize+','/utf8output','/codepage:65001','/warn:4','/warnaserror+',
        '/resource:studio/Studio.xaml,Studio.xaml','/resource:studio/Travel.xaml,Travel.xaml','/r:System.Web.Extensions.dll','/r:System.Xaml.dll','/r:System.Numerics.dll')
    foreach($lib in 'WindowsBase','PresentationCore','PresentationFramework'){$flags+="/r:$framework\WPF\$lib.dll"}
    & ".\studio\icon.ps1" -Path "$destination/Studio.ico"
    $flags+="/win32icon:$destination/Studio.ico",'/resource:examples/mount.ax,mount.ax'
    $sources=@(Get-ChildItem -LiteralPath studio -Filter '*.cs' -File|ForEach-Object {$_.FullName})
    if($Test) {
        $flags+='/target:exe','/define:TEST'
        $sources+=(Resolve-Path -LiteralPath 'studio/tests/Smoke.cs').Path
        $sources+=(Resolve-Path -LiteralPath 'studio/tests/SketchTests.cs').Path
        $sources+=(Resolve-Path -LiteralPath 'studio/tests/FeatureTests.cs').Path
        $sources+=(Resolve-Path -LiteralPath 'studio/tests/AdvancedTests.cs').Path
        $sources+=(Resolve-Path -LiteralPath 'studio/tests/CurveTests.cs').Path
        $sources+=(Resolve-Path -LiteralPath 'studio/tests/RimTests.cs').Path
        $sources+=(Resolve-Path -LiteralPath 'studio/tests/SurfaceTests.cs').Path
    }else{$flags+='/target:winexe'}
    & "$framework\csc.exe" @flags "/out:$destination/Axiom Studio.exe" @sources
    if($LASTEXITCODE){throw 'Studio compilation failed'}
    Copy-Item -LiteralPath $Engine -Destination "$destination/axiom.exe"
    New-Item -ItemType Directory "$destination/Examples" |Out-Null
    foreach($name in 'atelier','chair','table','mug','tide','press','rocker','meridian','shuttle','mount','plate-sketch','mounting-block','angled-bracket','swept-rail','contour-wheel','spiral-fin','window-housing','curved-flange','elbow-plate','branch-plate','flow-plate','variable-fillet'){
        Copy-Item -LiteralPath "examples/$name.ax" -Destination "$destination/Examples"
    }
    Copy-Item -LiteralPath 'examples/shuttle.physics.json','examples/meridian.physics.json','examples/press.json','examples/retention.json','examples/breakaway.json','examples/manufacture.json','studio/manufacture-cases.json','studio/lot-cases.json','examples/removal.json','examples/calibrate.json','examples/preload.json','examples/fitplan.json','examples/resonator.json','examples/rotor.json','examples/lifecycle.json','examples/bedding.json','examples/spindle.json','examples/installed.json','examples/bearing-curve.json','examples/response.json','examples/identify.json','examples/balance.json','examples/trials.json','examples/repeats.json','examples/stiffness.json','examples/magnitudes.json','examples/roll.json','examples/sweep.json','examples/curves.json','examples/phase.json','examples/load.json','examples/split.json','examples/bridge.json','examples/bridge-anchored.json','examples/survey.json','benchmarks/motion/measurements/survey-rigid.json','examples/duplex.json','examples/duplex-fit.json','examples/runup.json','examples/film.json','examples/film-rotor.json','examples/operating.json','examples/operating-rotor.json','examples/transfer.json','examples/transfer-probe.json','examples/transfer-paired.json','benchmarks/motion/measurements/resonator-observed.json','studio/preload-cases.json','studio/calibration-cases.json','studio/removal-cases.json','benchmarks/motion/measurements/push-observed.json','benchmarks/motion/measurements/retention-observed.json','examples/rocker.live.json','studio/Carriage.ax','studio/Carriage.physics.json','studio/HiddenPin.ax','studio/Crossfeed.ax','studio/HiddenBore.ax','studio/IndexConflict.ax','studio/RackDrive.ax','studio/TwinIndex.ax','studio/PilotDrive.ax' -Destination "$destination/Examples"
    Copy-Item -LiteralPath 'LICENSE','THIRD_PARTY.md','THIRD_PARTY_LICENSES.txt' -Destination $destination
    $guide=[IO.File]::ReadAllText((Resolve-Path -LiteralPath 'studio/README.md').Path)
    $guide=$guide.Replace('(../THIRD_PARTY.md)','(THIRD_PARTY.md)').Replace('(../examples/','(Examples/')
    [IO.File]::WriteAllText((Join-Path (Resolve-Path -LiteralPath $destination).Path 'README.md'),$guide)
    if(!$Test) {
        if(Test-Path -LiteralPath "$destination.zip"){throw "Archive already exists."}
        Compress-Archive -LiteralPath $destination -DestinationPath "$destination.zip"
    }
}finally{Pop-Location}
