param(
    [string]$Exe = "artifacts\publish\glide.exe",
    [string]$AppArgs = "",
    [int]$BudgetMB = 50,
    [int]$Seconds = 5,
    [int]$SampleMs = 200,
    [int]$Duration = 0,
    # Wait for a window of this class before measuring, and fail without one: a
    # program that never got going uses little memory too.
    [string]$WindowClass = ""
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $Exe)) {
    Write-Error "Executable not found: $Exe. Publish first: dotnet publish src\Glide.App -c Release -r win-x64 -o artifacts\publish"
}

if ([string]::IsNullOrWhiteSpace($AppArgs)) {
    $AppArgs = "--idle $Seconds"
}

$process = Start-Process -FilePath $Exe -ArgumentList $AppArgs -PassThru
$samples = New-Object System.Collections.Generic.List[double]

try {
    if ($WindowClass) {
        Add-Type -Namespace Glide -Name Windows -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string name, string title);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
'@
        $waited = [Diagnostics.Stopwatch]::StartNew()
        $owner = [uint32]0

        while ($owner -ne $process.Id) {
            if ($process.HasExited) { throw "The program ended with code $($process.ExitCode) before it had a window" }
            if ($waited.Elapsed.TotalSeconds -gt 30) {
                $process.Refresh()
                throw "No $WindowClass window after 30 s: $($process.Threads.Count) threads, $($process.TotalProcessorTime.TotalMilliseconds) ms of processor time"
            }

            Start-Sleep -Milliseconds 50
            $window = [Glide.Windows]::FindWindowW($WindowClass, [NullString]::Value)
            [void][Glide.Windows]::GetWindowThreadProcessId($window, [ref]$owner)
        }

        Write-Output "Window after $($waited.ElapsedMilliseconds) ms"
    }

    $stopAt = if ($Duration -gt 0) { (Get-Date).AddSeconds($Duration) } else { [datetime]::MaxValue }

    while (-not $process.HasExited -and (Get-Date) -lt $stopAt) {
        $process.Refresh()
        $samples.Add($process.WorkingSet64 / 1MB)
        Start-Sleep -Milliseconds $SampleMs
    }
}
finally {
    if (-not $process.HasExited) {
        $process.Kill()
        $process.WaitForExit()
    }
}

if ($samples.Count -eq 0) {
    Write-Error "Process exited before a sample was taken. Exit code: $($process.ExitCode)"
}

$sorted = $samples | Sort-Object
$p95Index = [math]::Min($sorted.Count - 1, [math]::Ceiling($sorted.Count * 0.95) - 1)

$result = [pscustomobject]@{
    Exe       = $Exe
    Args      = ($AppArgs -join " ")
    Samples   = $samples.Count
    AverageMB = [math]::Round(($samples | Measure-Object -Average).Average, 1)
    P95MB     = [math]::Round($sorted[$p95Index], 1)
    MaxMB     = [math]::Round($sorted[-1], 1)
    BudgetMB  = $BudgetMB
}

$result | Format-List

if ($result.P95MB -gt $BudgetMB) {
    Write-Error "Memory gate FAILED: p95 $($result.P95MB) MB exceeds budget $BudgetMB MB"
}

Write-Output "Memory gate passed: p95 $($result.P95MB) MB within $BudgetMB MB"
