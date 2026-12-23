# Installs a build as the index service, checks that it follows the disk,
# comes back after a crash and stops cleanly, and removes it again. With -From,
# another build is the service first, and has to hand over to this one.
#
# For machines without Glide, such as the ones CI runs on: it refuses to run
# where the service exists. Needs an elevated prompt.
param([Parameter(Mandatory)][string]$Exe, [string]$From)

$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
if ($From) { $From = (Resolve-Path $From).Path }
$index = "$env:ProgramData\Glide\index-$($env:SystemDrive[0])".ToLowerInvariant() + ".gidx"
$log = "$env:ProgramData\Glide\service.log"

if (Get-Service GlideIndex -ErrorAction SilentlyContinue) { throw "GlideIndex is installed on this machine." }
if (Test-Path "$env:ProgramData\Glide") { throw "$env:ProgramData\Glide exists already." }

function Wait-For([string]$What, [int]$Seconds, [scriptblock]$Condition) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not (& $Condition)) {
        if ($clock.Elapsed.TotalSeconds -gt $Seconds) { throw "Waited $Seconds s for $What." }
        Start-Sleep -Milliseconds 250
    }
    Write-Output ("{0}: {1:0.0} s" -f $What, $clock.Elapsed.TotalSeconds)
}

function Test-Found([string]$Name) {
    # Redirected through a pipe, because glide.exe has no console of its own.
    return [bool]((& $Exe --search $Name | Out-String) -match [regex]::Escape($Name))
}

function Get-Host { Get-CimInstance Win32_Service -Filter "Name='GlideIndex'" }

function Install-Service([string]$Program) {
    & $Program --service-install | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "$Program was not installed as the service." }

    $service = Get-Host
    if ($service.PathName -ne "`"$Program`" --service") { throw "The service runs $($service.PathName)." }
    if ($service.State -notin "Running", "Start Pending") { throw "The service is $($service.State)." }
}

$folder = "$env:SystemDrive\glide-smoke-$PID"
$rootFile = "$env:SystemDrive\glide-smoke-root-$PID.txt"

try {
    New-Item -ItemType Directory $folder | Out-Null
    Set-Content $rootFile ""

    if ($From) {
        Install-Service $From
        Wait-For "the first index, from the other build" 240 { Test-Path $index }
        $old = (Get-Item $index).LastWriteTimeUtc

        Install-Service $Exe
        if (-not (Test-Path $index)) { throw "The index was gone after the change of service." }
        Wait-For "the first index after the change" 240 { (Get-Item $index).LastWriteTimeUtc -gt $old }
    } else {
        Install-Service $Exe
        Wait-For "the first index" 240 { Test-Path $index }
    }

    if (-not (Test-Found (Split-Path -Leaf $rootFile))) { throw "A file in the root is not in the index." }

    Set-Content "$folder\zq-created-$PID.txt" ""
    Wait-For "a new file is found" 15 { Test-Found "zq-created-$PID.txt" }
    Remove-Item "$folder\zq-created-$PID.txt"
    Wait-For "a deleted file is gone" 15 { -not (Test-Found "zq-created-$PID.txt") }

    $first = (Get-Host).ProcessId
    $process = Get-Process -Id $first
    Write-Output ("memory: {0:0.0} MB now, {1:0.0} MB at most" -f ($process.WorkingSet64 / 1MB), ($process.PeakWorkingSet64 / 1MB))

    # Windows starts it again five seconds after a crash.
    Stop-Process -Id $first -Force
    Wait-For "it runs again after a crash" 60 { $now = (Get-Host).ProcessId; $now -ne 0 -and $now -ne $first }
    Wait-For "the crash is in the log" 60 { (Get-Content $log -Raw) -match "ended without stopping cleanly" }

    # In the middle of the rebuild that follows.
    sc.exe stop GlideIndex | Out-Null
    Wait-For "it stops" 40 { (Get-Service GlideIndex).Status -eq "Stopped" }
    if ((Get-Content $log)[-1] -notmatch " stopped$") { throw "The log does not end with a clean stop." }
    if (Get-ChildItem "$env:ProgramData\Glide\*.tmp") { throw "An unfinished file was left behind." }

    & $Exe --service-uninstall | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "The service was not removed." }
    if (Get-Service GlideIndex -ErrorAction SilentlyContinue) { throw "The service is still there." }
    Write-Output "PASSED"
}
finally {
    if (Test-Path $log) { Get-Content $log | ForEach-Object { "log: $_" } | Out-Host }
    if (Get-Service GlideIndex -ErrorAction SilentlyContinue) {
        sc.exe stop GlideIndex | Out-Null
        sc.exe delete GlideIndex | Out-Null
    }
    Remove-Item $folder, $rootFile, "$env:ProgramData\Glide" -Recurse -Force -ErrorAction SilentlyContinue
}
