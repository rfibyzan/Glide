# Puts Glide in a folder of its own, with its checksum. With -Tag it first makes
# sure that the program carries the number of that tag.
param(
    [string]$Exe = "rust\target\x86_64-pc-windows-msvc\release\glide-rs.exe",
    [string]$Out = "artifacts\release",
    [string]$Tag = ""
)

$ErrorActionPreference = "Stop"

$version = ([version](Get-Item $Exe).VersionInfo.FileVersion).ToString(3)
if ($Tag -and $Tag -ne "v$version") {
    throw "$Exe is version $version, but the tag is $Tag. The number is in rust\Cargo.toml."
}
Write-Host "glide-rs.exe $version, $((Get-Item $Exe).Length) bytes"

New-Item -ItemType Directory -Force $Out | Out-Null
$copy = Join-Path $Out "glide-rs.exe"
Copy-Item $Exe $copy

# The format of sha256sum, which can check it with -c.
$sum = "$((Get-FileHash $copy -Algorithm SHA256).Hash.ToLowerInvariant())  glide-rs.exe"
[IO.File]::WriteAllText((Join-Path (Resolve-Path $Out) "SHA256SUMS.txt"), "$sum`n")
