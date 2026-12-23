# Puts both versions of Glide in one folder, with their checksums. With -Tag it
# first makes sure that both carry the number of that tag.
param(
    [string]$CSharp = "artifacts\publish\glide.exe",
    [string]$Rust = "rust\target\x86_64-pc-windows-msvc\release\glide-rs.exe",
    [string]$Out = "artifacts\release",
    [string]$Tag = ""
)

$ErrorActionPreference = "Stop"

foreach ($file in $CSharp, $Rust) {
    $version = [version](Get-Item $file).VersionInfo.FileVersion

    if ($Tag -and $Tag -ne "v$($version.ToString(3))") {
        throw "$file is version $($version.ToString(3)), but the tag is $Tag. The number is in Directory.Build.props and rust\Cargo.toml."
    }

    Write-Host "$(Split-Path $file -Leaf) $($version.ToString(3)), $((Get-Item $file).Length) bytes"
}

New-Item -ItemType Directory -Force $Out | Out-Null
Copy-Item $CSharp (Join-Path $Out "glide.exe")
Copy-Item $Rust (Join-Path $Out "glide-rs.exe")

# The format of sha256sum, which can check it with -c.
$sums = foreach ($name in "glide.exe", "glide-rs.exe") {
    "$((Get-FileHash (Join-Path $Out $name) -Algorithm SHA256).Hash.ToLowerInvariant())  $name"
}
[IO.File]::WriteAllText((Join-Path (Resolve-Path $Out) "SHA256SUMS.txt"), ($sums -join "`n") + "`n")
