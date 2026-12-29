# Builds dist\QuickBar.exe. All it needs is rustup: no Visual Studio, no Windows SDK,
# the script installs the right toolchain itself if it is not there, see rust-toolchain.toml.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (!((rustup toolchain list) -match '^stable-x86_64-pc-windows-gnullvm')) {
    rustup toolchain install stable-x86_64-pc-windows-gnullvm --profile minimal --component clippy,rustfmt
    if ($LASTEXITCODE) { throw 'The toolchain did not install' }
}
cargo test --lib
if ($LASTEXITCODE) { throw 'Tests failed' }
# The exe would contain paths to library sources, and those contain the Windows user name. Replace it with ~.
$hide = "target.x86_64-pc-windows-gnullvm.rustflags=['--remap-path-prefix=$env:USERPROFILE=~']"
# Only these builds update themselves: a build of your own must not turn into somebody else's.
$env:QUICKBAR_OFFICIAL = '1'
cargo build --release --config $hide
if ($LASTEXITCODE) { throw 'Build failed' }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
$exe = "$target\x86_64-pc-windows-gnullvm\release\QuickBar.exe"
if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe)).Contains($env:USERPROFILE)) {
    throw "The exe still contains the path $env:USERPROFILE"
}
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item $exe dist\ -Force
Get-Item dist\QuickBar.exe
