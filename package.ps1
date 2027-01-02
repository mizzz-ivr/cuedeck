#requires -Version 7
param([string]$Compiler="$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe")
$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$oldFlags=$env:CARGO_ENCODED_RUSTFLAGS
try {
 $env:CARGO_ENCODED_RUSTFLAGS=(@($oldFlags,"--remap-path-prefix=$env:USERPROFILE=local")|Where-Object {$_}) -join [char]31
 cargo build --release --locked
 if($LASTEXITCODE){throw 'Rust build failed'}
} finally { $env:CARGO_ENCODED_RUSTFLAGS=$oldFlags }
$binary=[IO.File]::ReadAllBytes((Resolve-Path target/release/cuedeck.exe))
foreach($coding in @([Text.Encoding]::UTF8,[Text.Encoding]::Unicode)){
 if($coding.GetString($binary).Contains($env:USERPROFILE)){throw 'Local profile path found in executable'}
}
if(Test-Path dist){Move-Item -LiteralPath "$PSScriptRoot\dist" -Destination "$PSScriptRoot\target\dist-$([guid]::NewGuid())"}
New-Item -ItemType Directory dist\win\THIRD-PARTY |Out-Null
Copy-Item target\release\cuedeck.exe,LICENSE,README.md dist\win
$packages=(cargo metadata --locked --filter-platform x86_64-pc-windows-msvc --format-version 1|ConvertFrom-Json).packages
if(!$packages){throw 'Metadata unavailable'}
foreach($p in $packages){
 if(!$p.source){continue}
 $dir=Split-Path $p.manifest_path
 $files=Get-ChildItem -LiteralPath $dir -File|Where-Object Name -Match '^(LICENSE|COPYING|NOTICE)'
 if(!$files){throw "Missing license for $($p.name)"}
 $target="dist\win\THIRD-PARTY\$($p.name)-$($p.version).txt"
 "$($p.name) $($p.version) - $($p.license)"|Set-Content $target
 foreach($f in $files){Add-Content $target "--- $($f.Name) ---";Get-Content $f.FullName|Add-Content $target}
}
& .\bundle.ps1 target\release\cuedeck.exe dist\plugin
Compress-Archive dist\plugin\*.sdPlugin dist\plugin.zip
Move-Item -LiteralPath "$PSScriptRoot\dist\plugin.zip" -Destination "$PSScriptRoot\dist\win\CueDeck.streamDeckPlugin"
Compress-Archive dist\win\* dist\CueDeck-0.6.0-Windows-x64.zip
& $Compiler /Q setup.iss
if($LASTEXITCODE){throw 'Inno Setup failed'}
Get-ChildItem dist\*.exe,dist\*.zip|ForEach-Object {"$((Get-FileHash $_.FullName).Hash.ToLower())  $($_.Name)"}|Set-Content dist\SHA256SUMS.txt -Encoding ascii
