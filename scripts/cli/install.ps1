# SPDX-License-Identifier: Apache-2.0
# Installs the program `pinler` for this user on Windows, after checking the download against its checksum.
#
#   powershell -ExecutionPolicy Bypass -File install.ps1
#
# $env:PINLER_INSTALL_DIR     the folder for the program; %LOCALAPPDATA%\Programs\pinler by default
# $env:PINLER_INSTALL_FROM    where the archives and SHA256SUMS are: an address or a folder
# $env:PINLER_INSTALL_TARGET  the build to take, when the one chosen for this computer does not fit
$ErrorActionPreference = 'Stop'

$from = $env:PINLER_INSTALL_FROM
if (-not $from) { $from = 'https://github.com/ever-co/pinler/releases/latest/download' }
$into = $env:PINLER_INSTALL_DIR
if (-not $into) { $into = Join-Path $env:LOCALAPPDATA 'Programs\pinler' }
$target = $env:PINLER_INSTALL_TARGET
if (-not $target) {
    $machine = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture
    $cpu = if ($machine -eq [System.Runtime.InteropServices.Architecture]::Arm64) { 'aarch64' } else { 'x86_64' }
    $target = "$cpu-pc-windows-msvc"
}
$archive = "pinler-$target.zip"
$work = Join-Path ([System.IO.Path]::GetTempPath()) ("pinler-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null

function Get-PinlerFile([string] $Name) {
    $to = Join-Path $work $Name
    if ($from -match '^https?://') {
        Invoke-WebRequest -UseBasicParsing -Uri "$from/$Name" -OutFile $to
    } else {
        Copy-Item -LiteralPath (Join-Path $from $Name) -Destination $to
    }
    return $to
}

try {
    $sums = Get-PinlerFile 'SHA256SUMS'
    $file = Get-PinlerFile $archive
    $expected = Get-Content -LiteralPath $sums |
        ForEach-Object { , ($_ -split '\s+') } |
        Where-Object { $_[1] -eq $archive -or $_[1] -eq "*$archive" } |
        ForEach-Object { $_[0] } |
        Select-Object -First 1
    if (-not $expected) { throw "SHA256SUMS lists no $archive." }
    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
    if ($actual -ne $expected) {
        throw "The download of $archive does not match its checksum, so nothing was installed. Try again later."
    }
    $unpacked = Join-Path $work 'unpacked'
    Expand-Archive -LiteralPath $file -DestinationPath $unpacked
    New-Item -ItemType Directory -Force -Path $into | Out-Null
    Copy-Item -LiteralPath (Join-Path $unpacked 'pinler.exe') -Destination (Join-Path $into 'pinler.exe') -Force
    # The same program under its full name, which `ever pinler` starts.
    Copy-Item -LiteralPath (Join-Path $unpacked 'pinler.exe') -Destination (Join-Path $into 'ever-pinler.exe') -Force
    Write-Host "Pinler is installed: $(Join-Path $into 'pinler.exe')"
    $path = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (-not (($path -split ';') -contains $into)) {
        Write-Host "To type pinler anywhere, add $into to PATH:"
        Write-Host "  [Environment]::SetEnvironmentVariable('Path', `"`$([Environment]::GetEnvironmentVariable('Path', 'User'));$into`", 'User')"
    }
    Write-Host 'Next: pinler login'
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
