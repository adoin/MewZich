[CmdletBinding()]
param(
    [string]$PluginRepository = (Join-Path (Split-Path $PSScriptRoot -Parent) '../MewZich-plugins'),
    [ValidateRange(1,100)][int]$CpuPercent = 20,
    [ValidateRange(64,65536)][int]$MemoryMiB = 2048
)
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'This smoke entry uses the Windows resource launcher; the SDK itself is portable.' }
$root = Split-Path $PSScriptRoot -Parent
$scratchBase = if ($env:PI_SCRATCH_DIR) { $env:PI_SCRATCH_DIR } else { [IO.Path]::GetTempPath() }
$scratch = Join-Path $scratchBase 'mewzich-codec-smoke'
New-Item -ItemType Directory -Force $scratch | Out-Null
$reference = Join-Path $PluginRepository 'native-wav-reference/src/lib.rs'
if (-not (Test-Path $reference)) { throw 'The sibling plugin repository must contain native-wav-reference/src/lib.rs.' }
if (-not ('ResourceJob' -as [type])) { Add-Type -Path (Join-Path $root 'scripts/ResourceJob.cs') }
function Quote-Literal([string]$Value) { "'" + $Value.Replace("'", "''") + "'" }
$qRoot = Quote-Literal $root
$qScratch = Quote-Literal $scratch
$qReference = Quote-Literal (Resolve-Path $reference).Path
$body = @"
`$ErrorActionPreference='Stop'
`$env:CARGO_BUILD_JOBS='1'
`$env:CARGO_INCREMENTAL='0'
Set-Location $qRoot
`$scratch=$qScratch
`$target=Join-Path `$scratch 'target'
& cargo build -p mewzich-codec-host --locked --jobs 1 --target-dir `$target
if (`$LASTEXITCODE -ne 0) { exit `$LASTEXITCODE }
& cargo test -p mewzich-decoder-sdk -p mewzich-codec-host --locked --jobs 1 --target-dir `$target
if (`$LASTEXITCODE -ne 0) { exit `$LASTEXITCODE }
`$dependencies=Join-Path `$target 'debug/deps'
`$sdk=(Get-ChildItem `$dependencies -Filter 'libmewzich_decoder_sdk-*.rlib' | Select-Object -First 1).FullName
if (-not `$sdk) { throw 'Decoder SDK rlib missing' }
`$library=Join-Path `$scratch 'mewzich_wav_reference.dll'
& rustc --edition=2024 --crate-type=cdylib --crate-name=mewzich_wav_reference -C debuginfo=0 -C codegen-units=1 --extern "mewzich_decoder_sdk=`$sdk" -L "dependency=`$dependencies" $qReference -o `$library
if (`$LASTEXITCODE -ne 0) { exit `$LASTEXITCODE }
& node sdk/codec-smoke.mjs (Join-Path `$target 'debug/mewzich-codec-host.exe') `$library `$scratch
if (`$LASTEXITCODE -ne 0) { exit `$LASTEXITCODE }
& rustc --edition=2024 --test -C debuginfo=0 -C codegen-units=1 crates/mewzich-desktop/src/codec_process.rs -o (Join-Path `$scratch 'codec-process-tests.exe')
if (`$LASTEXITCODE -ne 0) { exit `$LASTEXITCODE }
& (Join-Path `$scratch 'codec-process-tests.exe')
exit `$LASTEXITCODE
"@
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($body))
Write-Host "Codec-only smoke: CPU $CpuPercent%, 2 logical processors, tree memory $MemoryMiB MiB; no GPUI compilation"
$code = [ResourceJob]::Run([Environment]::ProcessPath, "-NoLogo -NoProfile -NonInteractive -EncodedCommand $encoded", $root, $CpuPercent, 2, $MemoryMiB)
if ($code -ne 0) { throw "Codec smoke failed with exit code $code; resource limits were not relaxed." }
