# Codabra installer for Windows. Installs for the current user only: no administrator rights.
#
#   irm https://github.com/ndnci/codabra/releases/latest/download/install.ps1 | iex
#
# What it does, and nothing else:
#   1. downloads the release archive and the release's SHA256SUMS;
#   2. checks the archive against its checksum and stops if it does not match;
#   3. copies codabra.exe into $env:CODABRA_PREFIX\bin (default
#      %LOCALAPPDATA%\Programs\codabra\bin) and adds that folder to the user's PATH.
# $env:CODABRA_VERSION chooses the release (default: the latest). With $env:CODABRA_DESKTOP=1,
# the desktop application (codabra-desktop.exe, opened by `codabra ui`) is installed too; an
# installation that has it keeps it on update. Uninstall: delete the folder and remove it from
# PATH.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$repo = 'ndnci/codabra'
$prefix = if ($env:CODABRA_PREFIX) { $env:CODABRA_PREFIX } else { Join-Path $env:LOCALAPPDATA 'Programs\codabra' }
$version = if ($env:CODABRA_VERSION) { $env:CODABRA_VERSION.TrimStart('v') } else { 'latest' }

if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
    throw "no release for $($env:PROCESSOR_ARCHITECTURE): Codabra ships for 64-bit x86 Windows"
}
$target = 'x86_64-pc-windows-msvc'

if ($version -eq 'latest') {
    try {
        $version = (Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest").tag_name.TrimStart('v')
    } catch {
        # No stable release yet: the most recent pre-release.
        $release = Invoke-RestMethod "https://api.github.com/repos/$repo/releases?per_page=1"
        if (-not $release) { throw 'no release published yet' }
        $version = $release[0].tag_name.TrimStart('v')
    }
}
$bin = Join-Path $prefix 'bin'
$programs = @('codabra')
if ($env:CODABRA_DESKTOP -or (Test-Path (Join-Path $bin 'codabra-desktop.exe'))) { $programs += 'codabra-desktop' }
$base = "https://github.com/$repo/releases/download/v$version"
$work = Join-Path ([System.IO.Path]::GetTempPath()) ([System.IO.Path]::GetRandomFileName())
New-Item -ItemType Directory -Path $work | Out-Null
try {
    Invoke-WebRequest "$base/SHA256SUMS" -OutFile (Join-Path $work 'SHA256SUMS') -UseBasicParsing
    $sums = Get-Content (Join-Path $work 'SHA256SUMS')
    New-Item -ItemType Directory -Force -Path $bin | Out-Null
    foreach ($program in $programs) {
        $name = "$program-$version-$target.zip"
        Write-Host "Downloading $name..."
        Invoke-WebRequest "$base/$name" -OutFile (Join-Path $work $name) -UseBasicParsing

        $line = $sums | Where-Object { ($_ -split '\s+')[1] -in @($name, "*$name") } | Select-Object -First 1
        if (-not $line) { throw "$name is not listed in SHA256SUMS" }
        $expected = ($line -split '\s+')[0]
        $actual = (Get-FileHash (Join-Path $work $name) -Algorithm SHA256).Hash
        if ($expected -ne $actual.ToLowerInvariant()) { throw "checksum mismatch for ${name}: the download is damaged or was altered" }
        Write-Host "Checksum of $name verified."

        Expand-Archive (Join-Path $work $name) -DestinationPath $work
        $source = Join-Path $work "$program-$version-$target\bin\$program.exe"
        if (-not (Test-Path $source)) { throw "$name is not a Codabra release archive" }

        $exe = Join-Path $bin "$program.exe"
        # A running program (codabra.exe during an upgrade) cannot be overwritten, but it can be
        # renamed.
        Remove-Item "$exe.old" -Force -ErrorAction SilentlyContinue
        if (Test-Path $exe) { Move-Item $exe "$exe.old" -Force }
        Copy-Item $source $exe
    }

    $path = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (-not (($path -split ';') -contains $bin)) {
        [Environment]::SetEnvironmentVariable('Path', ((@($path, $bin) | Where-Object { $_ }) -join ';'), 'User')
        Write-Host "Added $bin to your PATH: open a new terminal to use codabra."
    }
    Write-Host ''
    Write-Host "Codabra $version was installed in $prefix."
    if ($programs -contains 'codabra-desktop') { Write-Host 'The desktop application opens with: codabra ui' }
    Write-Host 'Next: codabra create my-app'
} finally {
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
