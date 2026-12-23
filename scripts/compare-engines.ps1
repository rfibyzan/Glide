# Runs the C# and the Rust search engine over the same copy of the real index
# files and compares the first 100 rows of every query: path, score, kind and
# highlight. The rows name the user's files, so they stay in a temporary folder
# that is removed at the end.
param(
    [string]$IndexFolder = "$env:ProgramData\Glide",
    [string]$QueryFile = "$PSScriptRoot\..\rust\parity\real-queries.txt",
    [int]$ShowDifferences = 5
)

$ErrorActionPreference = "Stop"
$root = Resolve-Path "$PSScriptRoot\.."
$work = Join-Path ([IO.Path]::GetTempPath()) ("glide-compare-" + [guid]::NewGuid().ToString("N"))

function Read-Rows([string]$Path) {
    $byQuery = [ordered]@{}
    foreach ($line in [IO.File]::ReadAllLines($Path)) {
        if ($line.StartsWith("# ")) {
            $query = $line.Substring(2)
            $byQuery[$query] = New-Object System.Collections.Generic.List[string]
        } else {
            $byQuery[$query].Add($line)
        }
    }
    return $byQuery
}

try {
    New-Item -ItemType Directory $work | Out-Null

    # The service keeps changing its files; both engines must see the same ones.
    Get-ChildItem $IndexFolder -File | Where-Object { $_.Extension -in ".gidx", ".delta" } | Copy-Item -Destination $work

    dotnet build "$root\tests\Glide.Parity\Glide.Parity.csproj" -c Release -v quiet --nologo
    if ($LASTEXITCODE -ne 0) { throw "The C# side did not build." }

    Push-Location "$root\rust"
    try { cargo build --quiet --release --example dump } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw "The Rust side did not build." }

    & "$root\tests\Glide.Parity\bin\Release\net10.0\Glide.Parity.exe" dump $work $QueryFile "$work\csharp.txt"
    if ($LASTEXITCODE -ne 0) { throw "The C# side failed." }
    & "$root\rust\target\x86_64-pc-windows-msvc\release\examples\dump.exe" $work $QueryFile "$work\rust.txt"
    if ($LASTEXITCODE -ne 0) { throw "The Rust side failed." }

    $csharp = Read-Rows "$work\csharp.txt"
    $rust = Read-Rows "$work\rust.txt"
    $rows = 0
    $different = 0

    foreach ($query in $csharp.Keys) {
        $expected = $csharp[$query]
        $actual = $rust[$query]
        $rows += $expected.Count

        if (($expected -join "`n") -cne ($actual -join "`n")) {
            $different++
            Write-Output "DIFFERENT: '$query' ($($expected.Count) and $($actual.Count) rows)"
            Compare-Object $expected $actual -CaseSensitive | Select-Object -First $ShowDifferences |
                ForEach-Object { Write-Output "  $($_.SideIndicator) $($_.InputObject)" }
        }
    }

    Write-Output "$($csharp.Count) queries, $rows rows, $different different"
    if ($csharp.Count -eq 0 -or $csharp.Count -ne $rust.Count -or $different -gt 0) { exit 1 }
}
finally {
    if (Test-Path $work) { Remove-Item $work -Recurse -Force }
}
