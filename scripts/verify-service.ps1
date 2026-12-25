# Proves the index service on this machine's real volumes:
#
#   1. The program reads every volume and writes its index, which must open.
#   2. The service loop runs on the volume that holds this repository.
#
# Reading a volume needs administrator rights, so Windows asks for them once.
# The installed service, its index and its settings are not touched. The
# results name the user's files, so they stay in a temporary folder that is
# removed at the end.
param(
    [string]$Work,
    [string]$LiveTests
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path "$PSScriptRoot\..").Path
$release = "$root\rust\target\x86_64-pc-windows-msvc\release"

function Test-Elevated {
    $user = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
    return $user.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

# Runs a program and adds its highest memory use to what it printed.
function Invoke-Measured([string]$Name, [string]$Program, [string[]]$Arguments) {
    $start = New-Object Diagnostics.ProcessStartInfo $Program
    $start.Arguments = ($Arguments | ForEach-Object { '"' + ($_ -replace '\\$', '\\') + '"' }) -join " "
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $process = [Diagnostics.Process]::Start($start)
    $printed = $process.StandardOutput.ReadToEndAsync()
    $errors = $process.StandardError.ReadToEndAsync()
    $peak = 0

    while (-not $process.HasExited) {
        try { $process.Refresh(); $peak = [Math]::Max($peak, $process.PeakWorkingSet64) } catch { }
        Start-Sleep -Milliseconds 5
    }

    Write-Output ("  {0,-9} {1} (peak {2:0} MB)" -f $Name, ($printed.Result.Trim() -replace "\r?\n", "`n            "), ($peak / 1MB))
    if ($process.ExitCode -ne 0) { throw "$Name failed: $($errors.Result.Trim())" }
}

function Invoke-Checks {
    Invoke-Measured "build" "$release\glide-rs.exe" @("--service-build", "$Work\live")

    $indexes = @(Get-ChildItem "$Work\live\index-*.gidx")
    if (-not $indexes) { throw "No index was written." }
    foreach ($index in $indexes) { Invoke-Measured $index.BaseName "$release\glide-rs.exe" @("--index-info", $index.FullName) }

    Write-Output "Live tests:"
    $ErrorActionPreference = "Continue" # what a program says on stderr is no error yet
    & $LiveTests --ignored --nocapture --test-threads 1 2>&1 | ForEach-Object { "  $_" }
    if ($LASTEXITCODE -ne 0) { throw "The live tests failed." }
}

if ($Work) {
    # The elevated half: what it prints goes to a file, for the other half.
    try {
        Invoke-Checks *>&1 | Out-File "$Work\report.txt" -Encoding utf8
        exit 0
    } catch {
        "FAILED: $_" | Out-File "$Work\report.txt" -Encoding utf8 -Append
        exit 1
    }
}

Push-Location "$root\rust"
try {
    cargo build --quiet --release --bin glide-rs
    if ($LASTEXITCODE -ne 0) { throw "Glide did not build." }
    $built = cargo test --quiet -p glide-service --test live --no-run --message-format json | ForEach-Object { ConvertFrom-Json $_ }
    if ($LASTEXITCODE -ne 0) { throw "The live tests did not build." }
    $LiveTests = ($built | Where-Object { $_.executable -and $_.target.name -eq "live" }).executable
} finally { Pop-Location }

$Work = Join-Path ([IO.Path]::GetTempPath()) ("glide-verify-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory $Work | Out-Null

try {
    $arguments = "-NoProfile -ExecutionPolicy Bypass -Command `"& '$PSCommandPath' -Work '$Work' -LiveTests '$LiveTests'; exit `$LASTEXITCODE`""
    $options = @{ FilePath = "powershell.exe"; ArgumentList = $arguments; Wait = $true; PassThru = $true; WindowStyle = "Hidden" }
    if (-not (Test-Elevated)) { $options.Verb = "RunAs" }
    $process = Start-Process @options

    if (Test-Path "$Work\report.txt") { Get-Content "$Work\report.txt" -Encoding utf8 }
    if ($process.ExitCode -ne 0) { exit 1 }
}
finally {
    Remove-Item $Work -Recurse -Force
}
