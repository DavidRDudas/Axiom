# For a disposable GitHub-hosted Windows VM only. Never touch an existing Studio installation.
$ErrorActionPreference='Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:AXIOM_RUNNER_CLASS -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Run this installation test on a disposable hosted Windows runner.'
}
$version=(& ./target/release/axiom.exe --version)
if ($LASTEXITCODE) {throw 'Cannot determine engine version'}
$preview=$version -match '-(?:dev|beta|rc)\.\d+$'
$title=if($preview){'Axiom Studio Preview'}else{'Axiom Studio'}
$folder=Join-Path $env:LOCALAPPDATA $title
$shortcut=Join-Path ([Environment]::GetFolderPath('Programs')) "$title.lnk"
$key=if($preview){'HKCU:\Software\Axiom\StudioPreview'}else{'HKCU:\Software\Axiom\Studio'}
$stableFolder=Join-Path $env:LOCALAPPDATA 'Axiom Studio'
$stableLink=Join-Path ([Environment]::GetFolderPath('Programs')) 'Axiom Studio.lnk'
$stableKey='HKCU:\Software\Axiom\Studio'
foreach($item in $folder,$shortcut,$key,$stableFolder,$stableLink,$stableKey) {
    if (Test-Path -LiteralPath $item) {throw "Existing installation path $item"}
}
$archive='target/wix314-binaries.zip'
Invoke-WebRequest 'https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip' -OutFile $archive
$rcBuild=$version -match '-rc\.\d+$'
& ./studio/package.ps1 -WixArchive $archive -Output target/StudioCI -BuildUpgradeTest:$rcBuild
$msi=Get-ChildItem -LiteralPath target/StudioCI -File -Filter '*.msi'
if ($msi.Count -ne 1) {throw 'Expected a single MSI'}
function Invoke-StudioInstaller([string]$action,[IO.FileInfo]$package=$msi,[string]$stage='clean'){
    $log=Join-Path $env:RUNNER_TEMP "axiom-$stage-$action.log"
    $argsList=@("/$action",('"'+$package.FullName+'"'),'/qn','/norestart','/L*v',('"'+$log+'"'))
    $process=Start-Process -FilePath "$env:WINDIR\System32\msiexec.exe" -ArgumentList $argsList -WindowStyle Hidden -PassThru -Wait
    if ($process.ExitCode) {
        Select-String -Path $log -Pattern 'Return value 3' -Context 5,1 | Select-Object -First 2
        throw "Windows Installer returned $($process.ExitCode)"
    }
}
$zip=[IO.Path]::ChangeExtension($msi.FullName,'zip')
Expand-Archive -LiteralPath $zip -DestinationPath target/ZipCheck
$reference=(Get-Item -LiteralPath "target/ZipCheck/$($msi.BaseName)").FullName
$files=Get-ChildItem -LiteralPath $reference -Recurse -File
function Test-StudioPayload {
    if (!(Test-Path -LiteralPath $shortcut) -or !(Test-Path -LiteralPath $key)) {throw 'Missing Start menu shortcut or registration'}
    if ((& "$folder/axiom.exe" --version) -ne $version) {throw 'Wrong installed engine'}
    if ((Get-ItemPropertyValue -LiteralPath $key -Name Version) -ne ($version -split '-')[0]) {
        throw 'Incorrect numeric version'
    }
    if ($files.Count -ne (Get-ChildItem -LiteralPath $folder -Recurse -File).Count) {throw 'Installed file count differs'}
    foreach($file in $files) {
        $path=Join-Path $folder $file.FullName.Substring($reference.Length+1)
        if ((Get-FileHash -LiteralPath $file.FullName).Hash -ne (Get-FileHash -LiteralPath $path).Hash) {throw "File mismatch $path"}
    }
    Write-Output "Verified $($files.Count) installed files against the portable ZIP."
    $entry=(New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
    if ($entry.TargetPath -ne "$folder\Axiom Studio.exe" -or $entry.WorkingDirectory.TrimEnd('\') -ne $folder) {
        throw 'Start menu shortcut points outside the installed application.'
    }
    Write-Output 'Start menu shortcut target and working directory verified.'
}
Invoke-StudioInstaller 'i'
try {
    Test-StudioPayload
    & "$folder/axiom.exe" solve "$folder/Examples/mount.ax" --set boltSpacing=80mm --contacts
    if ($LASTEXITCODE) {throw 'Installed engine failed'}
    foreach ($model in 'swept-rail','curved-flange','window-housing','contour-wheel','spiral-fin') {
        $stl="target/installed-$model.stl"
        $report=(& "$folder/axiom.exe" export "$folder/Examples/$model.ax" --out $stl --json | ConvertFrom-Json)
        if ($LASTEXITCODE -or $report.status -ne 'passed_screen' -or
            $report.output.format -ne 'binary_stl' -or $report.output.units -ne 'mm' -or
            $report.triangles -le 0 -or (Get-Item -LiteralPath $stl).Length -ne (84+50*$report.triangles)) {
            throw "Installed STL export failed for $model"
        }
        Write-Output "Verified installed $model STL with $($report.triangles) triangles."
    }
    & ./studio/tests/installed-guide.ps1 -Studio "$folder/Axiom Studio.exe" -Output target/InstalledGuide.exe
} finally {
    Invoke-StudioInstaller 'x'
}
if ((Test-Path -LiteralPath $shortcut) -or (Test-Path -LiteralPath "$folder/Axiom Studio.exe") -or
    (Test-Path -LiteralPath "$folder/axiom.exe") -or (Test-Path -LiteralPath "$folder/Examples/mount.ax") -or
    (Get-ItemPropertyValue -LiteralPath $key -Name Version -ErrorAction SilentlyContinue)) {
    throw 'Studio uninstall left installed files behind.'
}
Write-Output 'Uninstall verified.'

# Repeat with the published MSI present. The preview must leave it intact.
# The next stable build must upgrade it in place.
$old='AxiomStudio-v0.2.0-windows-x64.msi'
Invoke-WebRequest "https://github.com/DavidRDudas/Axiom/releases/download/v0.2.0/$old" -OutFile "target/$old"
$baseline=Get-Item -LiteralPath "target/$old"
if ((Get-FileHash -LiteralPath $baseline.FullName -Algorithm SHA256).Hash -ne
    'DED20B1FBECF7E99F662E50EBF8B3F043761C66F18F5E039627DE95D8E5E2EFC') {
    throw 'Unexpected v0.2.0 MSI'
}
function Test-StudioRegistration([IO.FileInfo]$package,[bool]$installed) {
    $installer=New-Object -ComObject WindowsInstaller.Installer
    $database=$installer.OpenDatabase($package.FullName,0)
    $view=$database.OpenView("SELECT ``Value`` FROM ``Property`` WHERE ``Property`` = 'ProductCode'")
    [void]$view.Execute()
    $code=$view.Fetch().StringData(1)
    $view.Close()
    $state=$installer.ProductState($code)
    # Windows Installer INSTALLSTATE_DEFAULT and INSTALLSTATE_UNKNOWN.
    $expected=if($installed){5}else{-1}
    if ($state -ne $expected) {throw "Unexpected MSI state $state for $($package.Name), expected $expected"}
    Write-Output "MSI registration verified for $($package.Name) (installed=$installed)."
}
function Test-PreviousProject {
    $model=(& "$folder/axiom.exe" solve $project --set boltSpacing=80mm --contacts --json | ConvertFrom-Json)
    if ($LASTEXITCODE -or $model.overrides.boltSpacing -ne '80mm' -or !$model.solver.converged -or
        !$model.contacts.complete -or $model.contacts.pairs.Count -ne 1 -or
        $model.solver.max_hard_error_m -ne 0 -or $model.rotation.max_error_rad -ne 0) {
        throw 'Failed to solve the v0.2.0 bearing mount with 80 mm bolt spacing'
    }
    Write-Output 'Saved v0.2.0 mount solved at 80 mm with zero translation and rotation error and one complete contact query.'
}
function Get-StableSnapshot {
    if ((Get-ItemPropertyValue -LiteralPath $stableKey -Name Version) -ne '0.2.0' -or
        (& "$stableFolder/axiom.exe" --version) -ne '0.2.0') {throw 'Stable version changed'}
    $entry=(New-Object -ComObject WScript.Shell).CreateShortcut($stableLink)
    if ($entry.TargetPath -ne "$stableFolder\Axiom Studio.exe") {throw 'Stable shortcut changed'}
    foreach ($file in (Get-ChildItem -LiteralPath $stableFolder -File -Recurse | Sort-Object FullName)) {
        $file.FullName + ' ' + (Get-FileHash -LiteralPath $file.FullName).Hash
    }
}
Invoke-StudioInstaller 'i' $baseline 'baseline'
$baselinePresent=$true
try {
    Test-StudioRegistration $baseline $true
    $original=Get-StableSnapshot
    $project='target/project-from-v020.ax'
    Copy-Item -LiteralPath "$stableFolder/Examples/mount.ax" -Destination $project
    $projectHash=(Get-FileHash -LiteralPath $project).Hash
    Invoke-StudioInstaller 'i' $msi 'compatibility'
    $baselinePresent=$preview
    try {
        if ($preview -and (Compare-Object $original (Get-StableSnapshot))) {throw 'Preview changed stable files'}
        Test-StudioPayload
        Test-StudioRegistration $baseline $preview
        Test-StudioRegistration $msi $true
        Test-PreviousProject
    } finally {
        Invoke-StudioInstaller 'x' $msi 'compatibility'
    }
    Test-StudioRegistration $msi $false
    if ($preview -and (Compare-Object $original (Get-StableSnapshot))) {throw 'Preview removal changed stable files'}
    if ($rcBuild) {
        $upgrade=Get-Item -LiteralPath target/StudioCI/build/upgrade-test.msi
        Invoke-StudioInstaller 'i' $upgrade 'upgrade-rc'
        $baselinePresent=$false
        try {
            & {
                $folder=$stableFolder
                $shortcut=$stableLink
                $key=$stableKey
                Test-StudioPayload
                Test-StudioRegistration $baseline $false
                Test-StudioRegistration $upgrade $true
                Test-PreviousProject
            }
        } finally {
            Invoke-StudioInstaller 'x' $upgrade 'upgrade-rc'
        }
        Test-StudioRegistration $upgrade $false
        Write-Output 'Rehearsed stable upgrade with the release candidate payload.'
    }
} finally {
    if ($baselinePresent) {Invoke-StudioInstaller 'x' $baseline 'baseline'}
}
Test-StudioRegistration $baseline $false
foreach($item in $folder,$shortcut,$stableFolder,$stableLink) {
    if (Test-Path -LiteralPath $item) {throw "Files remained after uninstall at $item"}
}
if ((Get-FileHash -LiteralPath $project).Hash -ne $projectHash) {throw 'Saved v0.2.0 project changed'}
Write-Output "Verified installation with v0.2.0 and preserved project (preview=$preview)."
