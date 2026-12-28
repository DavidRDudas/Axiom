param([Parameter(Mandatory)][string]$Studio,
      [Parameter(Mandatory)][string]$Output)
$ErrorActionPreference='Stop'
$framework="$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
$flags=@('/nologo','/platform:x64','/target:exe','/warnaserror+','/codepage:65001','/r:System.Xaml.dll')
foreach ($lib in 'WindowsBase','PresentationCore','PresentationFramework') {
    $flags+="/r:$framework\WPF\$lib.dll"
}
if (Test-Path -LiteralPath $Output) {throw 'Choose a fresh test executable path.'}
$source=(Get-Item -LiteralPath (Join-Path $PSScriptRoot 'InstalledGuide.cs')).FullName
& "$framework\csc.exe" @flags "/out:$Output" $source
if ($LASTEXITCODE) {throw 'Could not build the installed application test.'}
$exe=(Resolve-Path -LiteralPath $Studio).Path
& (Resolve-Path -LiteralPath $Output).Path $exe
if ($LASTEXITCODE) {throw 'Installed Studio guide failed.'}
