# For a disposable GitHub-hosted Windows VM only. Never touch an existing Studio installation.
$ErrorActionPreference='Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:AXIOM_RUNNER_CLASS -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Run this installation test on a disposable hosted Windows runner.'
}
$version=(& ./target/release/axiom.exe --version)
if ($LASTEXITCODE) {throw 'Cannot determine engine version'}
$preview=$version -match '-(?:dev|beta)\.\d+$'
$title=if($preview){'Axiom Studio Preview'}else{'Axiom Studio'}
$folder=Join-Path $env:LOCALAPPDATA $title
$shortcut=Join-Path ([Environment]::GetFolderPath('Programs')) "$title.lnk"
$key=if($preview){'HKCU:\Software\Axiom\StudioPreview'}else{'HKCU:\Software\Axiom\Studio'}
foreach($item in $folder,$shortcut,$key) {
    if (Test-Path -LiteralPath $item) {throw "Existing installation path $item"}
}
$archive='target/wix314-binaries.zip'
Invoke-WebRequest 'https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip' -OutFile $archive
& ./studio/package.ps1 -WixArchive $archive -Output target/StudioCI
$msi=Get-ChildItem -LiteralPath target/StudioCI -File -Filter '*.msi'
if ($msi.Count -ne 1) {throw 'Expected a single MSI'}
function Invoke-StudioInstaller([string]$action){
    $log=Join-Path $env:RUNNER_TEMP "axiom-$action.log"
    $argsList=@("/$action",('"'+$msi.FullName+'"'),'/qn','/norestart','/L*v',('"'+$log+'"'))
    $process=Start-Process -FilePath "$env:WINDIR\System32\msiexec.exe" -ArgumentList $argsList -WindowStyle Hidden -PassThru -Wait
    if ($process.ExitCode) {
        Select-String -Path $log -Pattern 'Return value 3' -Context 5,1 | Select-Object -First 2
        throw "Windows Installer returned $($process.ExitCode)"
    }
}
Invoke-StudioInstaller 'i'
try {
    if (!(Test-Path -LiteralPath $shortcut) -or !(Test-Path -LiteralPath $key)) {throw 'Missing Start menu shortcut or registration'}
    $zip=[IO.Path]::ChangeExtension($msi.FullName,'zip')
    Expand-Archive -LiteralPath $zip -DestinationPath target/ZipCheck
    $reference=(Get-Item -LiteralPath "target/ZipCheck/$($msi.BaseName)").FullName
    $files=Get-ChildItem -LiteralPath $reference -Recurse -File
    if ($files.Count -ne (Get-ChildItem -LiteralPath $folder -Recurse -File).Count) {throw 'Installed file count differs'}
    foreach($file in $files) {
        $path=Join-Path $folder $file.FullName.Substring($reference.Length+1)
        if ((Get-FileHash -LiteralPath $file.FullName).Hash -ne (Get-FileHash -LiteralPath $path).Hash) {throw "File mismatch $path"}
    }
    & "$folder/axiom.exe" solve "$folder/Examples/mount.ax" --set boltSpacing=80mm --contacts
    if ($LASTEXITCODE) {throw 'Installed engine failed'}
    foreach ($model in 'swept-rail','curved-flange','window-housing') {
        $stl="target/installed-$model.stl"
        $report=(& "$folder/axiom.exe" export "$folder/Examples/$model.ax" --out $stl --json | ConvertFrom-Json)
        if ($LASTEXITCODE -or $report.status -ne 'passed_screen' -or
            $report.output.format -ne 'binary_stl' -or $report.output.units -ne 'mm' -or
            $report.triangles -le 0 -or (Get-Item -LiteralPath $stl).Length -ne (84+50*$report.triangles)) {
            throw "Installed STL export failed for $model"
        }
        Write-Output "Verified installed $model STL with $($report.triangles) triangles."
    }
    Write-Output "Verified $($files.Count) installed files against the portable ZIP."
    $entry=(New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
    if ($entry.TargetPath -ne "$folder\Axiom Studio.exe" -or $entry.WorkingDirectory.TrimEnd('\') -ne $folder) {
        throw 'Start menu shortcut points outside the installed application.'
    }
    Write-Output 'Start menu shortcut target and working directory verified.'
    & ./studio/tests/installed-guide.ps1 -Studio $entry.TargetPath -Output target/InstalledGuide.exe
} finally {
    Invoke-StudioInstaller 'x'
}
if ((Test-Path -LiteralPath $shortcut) -or (Test-Path -LiteralPath "$folder/Axiom Studio.exe") -or
    (Test-Path -LiteralPath "$folder/axiom.exe") -or (Test-Path -LiteralPath "$folder/Examples/mount.ax") -or
    (Get-ItemPropertyValue -LiteralPath $key -Name Version -ErrorAction SilentlyContinue)) {
    throw 'Studio uninstall left installed files behind.'
}
Write-Output 'Uninstall verified.'
