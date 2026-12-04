[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('windows-x64','macos-arm64')][string]$Platform,
    [Parameter(Mandatory)][string]$Version,
    [string]$TargetDirectory = 'target/release',
    [string]$OutputDirectory = 'dist'
)
$ErrorActionPreference = 'Stop'
$manifest = Get-Content (Join-Path $PSScriptRoot '../Cargo.toml') -Raw
$workspaceVersion = [regex]::Match($manifest, '(?ms)^\[workspace\.package\]\s*.*?^version\s*=\s*"([^"]+)"').Groups[1].Value
if ($Version -cne $workspaceVersion -or $Version -notmatch '^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$') { throw 'Release version must equal workspace.package.version' }
if (($Platform -eq 'windows-x64' -and -not $IsWindows) -or ($Platform -eq 'macos-arm64' -and -not $IsMacOS)) { throw 'Package on the matching native runner' }
$stage = Join-Path ([IO.Path]::GetTempPath()) ('mewzich-package-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $stage | Out-Null
New-Item -ItemType Directory -Path $OutputDirectory -Force | Out-Null
$name = "MewZich-$Version-$Platform"
try {
    $destination = Join-Path $stage $name
    $binaries = $destination
    if ($Platform -eq 'macos-arm64') { $binaries = Join-Path $destination 'MewZich.app/Contents/MacOS' }
    New-Item -ItemType Directory -Path $binaries -Force | Out-Null
    $suffix = if ($Platform -eq 'windows-x64') { '.exe' } else { '' }
    foreach ($binary in @('mewzich','mewzich-codec-host')) {
        $source = Join-Path $TargetDirectory ($binary + $suffix)
        if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw "Required binary absent: $source" }
        Copy-Item -LiteralPath $source -Destination $binaries
    }
    if ($Platform -eq 'macos-arm64') {
        $plist = @"
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>io.github.adoin.mewzich</string>
<key>CFBundleName</key><string>MewZich</string>
<key>CFBundleExecutable</key><string>mewzich</string>
<key>CFBundleIconFile</key><string>mewzich</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$Version</string>
<key>CFBundleVersion</key><string>$Version</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
"@
        Set-Content -LiteralPath (Join-Path $destination 'MewZich.app/Contents/Info.plist') -Value $plist -Encoding utf8NoBOM
        $resources = Join-Path $destination 'MewZich.app/Contents/Resources'
        New-Item -ItemType Directory -Path $resources -Force | Out-Null
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot '../crates/mewzich-desktop/assets/mewzich.icns') -Destination (Join-Path $resources 'mewzich.icns')
        & chmod +x (Join-Path $binaries 'mewzich') (Join-Path $binaries 'mewzich-codec-host')
        if ($LASTEXITCODE -ne 0) { throw 'chmod failed' }
    }
    Set-Content -LiteralPath (Join-Path $destination 'UNSIGNED.txt') -Value 'Unsigned build. macOS package is not notarized. Keep mewzich-codec-host adjacent to mewzich.'
    $output = (Resolve-Path $OutputDirectory).Path
    if ($Platform -eq 'windows-x64') {
        # Per-user Inno Setup installer; both executables land in one folder.
        $iscc = (Get-Command iscc -ErrorAction SilentlyContinue).Source
        if (-not $iscc) { $iscc = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6/ISCC.exe' }
        if (-not (Test-Path -LiteralPath $iscc -PathType Leaf)) { throw 'Inno Setup 6 (ISCC.exe) is required to build the Windows installer' }
        $archive = Join-Path $output ($name + '-setup.exe')
        if (Test-Path -LiteralPath $archive) { throw 'Refusing to overwrite installer' }
        & $iscc /Qp "/DAppVersion=$Version" "/DSourceDir=$destination" "/O$output" "/F$name-setup" (Join-Path $PSScriptRoot '../installer/mewzich.iss')
        if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed' }
        if (-not (Test-Path -LiteralPath $archive -PathType Leaf)) { throw 'Installer was not produced' }
    } else {
        # Drag-to-Applications disk image.
        $archive = Join-Path $output ($name + '.dmg')
        if (Test-Path -LiteralPath $archive) { throw 'Refusing to overwrite disk image' }
        & ln -s /Applications (Join-Path $destination 'Applications')
        if ($LASTEXITCODE -ne 0) { throw 'Applications link failed' }
        & hdiutil create -volname 'MewZich' -srcfolder $destination -fs HFS+ -format UDZO -ov $archive
        if ($LASTEXITCODE -ne 0) { throw 'hdiutil failed' }
    }
    $digest = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath ($archive + '.sha256') -Value "$digest  $([IO.Path]::GetFileName($archive))" -Encoding ascii
    Write-Host "Packaged $archive"
} finally { Remove-Item -LiteralPath $stage -Recurse -Force }
