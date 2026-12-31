# Build both distributions from the same new staging directory. The WiX archive is build-only.
param([Parameter(Mandatory)][string]$WixArchive,
      [string]$Engine='target/release/axiom.exe',
      [ValidatePattern('^target/[a-zA-Z0-9_-]+$')][string]$Output='target/StudioRelease',
      [switch]$BuildUpgradeTest)
$ErrorActionPreference='Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $expected='6AC824E1642D6F7277D0ED7EA09411A508F6116BA6FAE0AA5F2C7DAA2FF43D31'
    if ((Get-FileHash -LiteralPath $WixArchive -Algorithm SHA256).Hash -ne $expected) {
        throw 'Expected the official WiX 3.14.1 wix314-binaries.zip.'
    }
    $enginePath=(Resolve-Path -LiteralPath $Engine).Path
    $version=(& $enginePath --version)
    if ($LASTEXITCODE -or $version -notmatch '^(\d+\.\d+\.\d+)(-(?:dev|beta|rc)\.\d+)?$') {
        throw 'Expected a stable version or a numbered dev, beta or rc build.'
    }
    $numeric=$Matches[1]
    $channel=if ($Matches[2]) {'Preview'} else {'Stable'}
    if ($BuildUpgradeTest -and $version -notmatch '-rc\.\d+$') {throw 'Upgrade rehearsal requires a release candidate.'}
    $name="AxiomStudio-v$version-windows-x64"
    if (Test-Path -LiteralPath $Output) {throw 'Choose a fresh package directory.'}
    $dest=(New-Item -ItemType Directory -Path $Output).FullName
    $work=(New-Item -ItemType Directory -Path "$dest/build").FullName
    $wix="$work/wix"
    Expand-Archive -LiteralPath $WixArchive -DestinationPath $wix
    & "$PSScriptRoot/build.ps1" -Engine $enginePath -Output "target/$name" -StagingRoot $dest
    $source="$dest/$name"
    if ((Get-Item -LiteralPath "$source/Axiom Studio.exe").VersionInfo.ProductVersion -ne $version) {
        throw 'Studio and CLI versions must agree.'
    }
    $utf8=[Text.UTF8Encoding]::new($false)
    $license=[IO.File]::ReadAllText("$source/LICENSE")
    $rtf=$license.Replace('\','\\').Replace('{','\{').Replace('}','\}').Replace([string][char]13,'').Replace([string][char]10,'\par ')
    [IO.File]::WriteAllText("$work/License.rtf",'{\rtf1\ansi{\fonttbl{\f0 Segoe UI;}}\f0\fs18 '+$rtf+'}',$utf8)

    foreach ($group in 'Program','Examples') {
        $folder=if ($group -eq 'Program') {$source} else {"$source/Examples"}
        $lines=@('<Include xmlns="http://schemas.microsoft.com/wix/2006/wi">')
        foreach ($file in Get-ChildItem -File -LiteralPath $folder | Sort-Object Name) {
            $id=if ($file.Name -eq 'Axiom Studio.exe') {'StudioExe'} else {$group+'_'+($file.Name -replace '[^A-Za-z0-9_]','_')}
            $path=[Security.SecurityElement]::Escape($file.FullName)
            $lines+='<File Id="'+$id+'" Source="'+$path+'" />'
        }
        $lines+='</Include>'
        [IO.File]::WriteAllLines("$work/$group.wxi",[string[]]$lines,$utf8)
    }
    $extensions=@('-ext',"$wix/WixUIExtension.dll",'-ext',"$wix/WixNetFxExtension.dll")
    function New-StudioInstaller([string]$kind,[string]$stem,[string]$outfile) {
        & "$wix/candle.exe" -nologo -arch x64 @extensions "-I$work" "-dChannel=$kind" "-dSource=$source" "-dVersion=$numeric" "-dLicense=$work/License.rtf" -out "$work/$stem.wixobj" "$PSScriptRoot/installer/Studio.wxs"
        if ($LASTEXITCODE) {throw 'Failed to compile Studio installer.'}
        # ICE91 checks whether a package also supports per-machine installation. This MSI is per-user only.
        & "$wix/light.exe" -nologo @extensions -sice:ICE91 -cultures:en-us -pdbout "$work/$stem.wixpdb" -out $outfile "$work/$stem.wixobj"
        if ($LASTEXITCODE) {throw 'Failed to link or validate Studio installer.'}
    }
    New-StudioInstaller $channel Studio "$dest/$name.msi"
    if ($BuildUpgradeTest) {
        # Disposable runner only. Keep this outside the release assets and manifest.
        New-StudioInstaller Stable upgrade-test "$work/upgrade-test.msi"
    }
    $sums=foreach ($ext in 'msi','zip') {
        $hash=(Get-FileHash -Algorithm SHA256 -LiteralPath "$dest/$name.$ext").Hash.ToLowerInvariant()
        "$hash  $name.$ext"
    }
    [IO.File]::WriteAllLines("$dest/SHA256SUMS.txt",[string[]]$sums,$utf8)
    $sums
} finally { Pop-Location }
