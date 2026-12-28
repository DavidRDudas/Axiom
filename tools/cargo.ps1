# Use project-local MinGW tools when present. The caller's PATH is restored afterwards.
$previous = $env:PATH
try {
    $bin = Join-Path $PSScriptRoot '..\target\build-tools\ucrt64\bin'
    if (Test-Path -LiteralPath "$bin\dlltool.exe") {
        $env:PATH = "$bin;$env:ProgramFiles\Git\ucrt64\bin;$previous"
    }
    & cargo @args
    $rc = $LASTEXITCODE
} finally { $env:PATH = $previous }
exit $rc
