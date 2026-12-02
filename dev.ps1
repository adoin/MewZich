[CmdletBinding()]
param(
    [ValidateSet('Validate','CheckCore','Check','Test','Build','Run')][string]$Action = 'Validate',
    [ValidateRange(1,100)][int]$CpuPercent = 20,
    [ValidateRange(1,64)][int]$LogicalProcessors = 2,
    [ValidateRange(64,65536)][int]$MemoryMiB = 2048,
    [switch]$SmokeTest
)
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'This resource-limited launcher requires Windows and PowerShell 7.' }
$env:CARGO_BUILD_JOBS = '1'
$env:CARGO_INCREMENTAL = '0'
if (-not ('ResourceJob' -as [type])) { Add-Type -Path (Join-Path $PSScriptRoot 'scripts/ResourceJob.cs') }
$commands = @{
    Validate = 'node scripts/check.mjs --validate'
    CheckCore = 'node scripts/check.mjs --core'
    Check = 'cargo check --workspace --locked --jobs 1'
    Test = 'cargo test --workspace --locked --jobs 1'
    Build = 'cargo build --workspace --locked --jobs 1'
    Run = 'cargo build --workspace --locked --jobs 1; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; $buildRoot = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path (Get-Location) "target" }; & (Join-Path $buildRoot "debug/mewzich.exe")'
}
$command = if ($SmokeTest) { 'exit 0' } else { $commands[$Action] + '; exit $LASTEXITCODE' }
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($command))
$pwsh = [Environment]::ProcessPath
Write-Host "Windows Job: CPU $CpuPercent%, $LogicalProcessors logical processors, tree memory $MemoryMiB MiB; jobs=1; incremental=0"
# Exceptions stop execution; there is deliberately no unbounded fallback.
$exitCode = [ResourceJob]::Run($pwsh, "-NoLogo -NoProfile -NonInteractive -EncodedCommand $encoded", $PSScriptRoot, $CpuPercent, $LogicalProcessors, $MemoryMiB)
exit $exitCode
