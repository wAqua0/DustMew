param([switch]$Arm64)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$oldTemp = $env:TEMP
$oldTmp = $env:TMP
$oldPath = $env:Path
$oldRustFlags = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $env:Path = "$HOME\.cargo\bin;$env:Path"
    $env:TMP = $env:TEMP = (New-Item -ItemType Directory -Force -Path tmp).FullName
    # Keep local user paths out of the portable executable.
    $env:CARGO_ENCODED_RUSTFLAGS = @('-C', 'target-feature=+crt-static', "--remap-path-prefix=$HOME=build") -join [char]31
    cargo +stable test --locked
    if ($LASTEXITCODE) { throw 'Tests failed' }
    $target = if ($Arm64) { 'aarch64-pc-windows-msvc' } else { 'x86_64-pc-windows-msvc' }
    $name = if ($Arm64) { 'DustMew.arm64.exe' } else { 'DustMew.exe' }
    cargo +stable build --release --locked --target $target
    if ($LASTEXITCODE) { throw 'Build failed' }
    New-Item -ItemType Directory -Force -Path dist | Out-Null
    Copy-Item -LiteralPath "target\$target\release\dustmew.exe" -Destination "dist\$name" -Force
    $zip = [IO.Path]::ChangeExtension("dist\$name", '.zip')
    Compress-Archive -LiteralPath "dist\$name" -DestinationPath $zip -Force
    Get-Item -LiteralPath "dist\$name", $zip | Select-Object FullName, Length
} finally {
    $env:TEMP = $oldTemp
    $env:TMP = $oldTmp
    $env:Path = $oldPath
    $env:CARGO_ENCODED_RUSTFLAGS = $oldRustFlags
    Pop-Location
}
