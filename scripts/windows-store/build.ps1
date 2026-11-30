# Build the x64 Microsoft Store edition and produce an unsigned MSIX for Partner Center.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^[A-Za-z0-9.-]{3,50}$')][string]$PackageName,
    [Parameter(Mandatory)][string]$Publisher,
    [Parameter(Mandatory)][string]$PublisherDisplayName,
    [string]$DisplayName = 'Undertone',
    [string]$OutputDirectory = 'src-tauri/target/store'
)

$ErrorActionPreference = 'Stop'
$root = Join-Path $PSScriptRoot '../..'
$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
$makeAppx = Get-Command makeappx.exe -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source
if (!$makeAppx) {
    $sdkBin = Join-Path ([Environment]::GetEnvironmentVariable('ProgramFiles(x86)')) 'Windows Kits\10\bin'
    $makeAppx = Get-ChildItem "$sdkBin\*\x64\makeappx.exe" -ErrorAction SilentlyContinue |
        Sort-Object { [version]$_.Directory.Parent.Name } -Descending |
        Select-Object -First 1 -ExpandProperty FullName
}
if (!$makeAppx) { throw 'MakeAppx.exe is required. Install the Windows SDK.' }

Push-Location $root
try {
    $config = Get-Content -LiteralPath 'src-tauri/tauri.conf.json' -Raw | ConvertFrom-Json
    $version = [version]$config.version
    # Store requires a nonzero first component and reserves the fourth component.
    $msixVersion = [version]::new(($version.Major + 1), $version.Minor, $version.Build, 0)
    $temp = Get-Item -LiteralPath ([IO.Path]::GetTempPath())
    $staging = New-Item -ItemType Directory -Path (Join-Path $temp.FullName "undertone-store-$([guid]::NewGuid())")
    try {
        [xml]$manifest = Get-Content -LiteralPath "$PSScriptRoot/AppxManifest.xml" -Raw
        $manifest.Package.Identity.Name = $PackageName
        $manifest.Package.Identity.Publisher = $Publisher
        $manifest.Package.Identity.Version = $msixVersion.ToString()
        $manifest.Package.Properties.DisplayName = $DisplayName
        $manifest.Package.Properties.PublisherDisplayName = $PublisherDisplayName
        $manifest.Package.Applications.Application.VisualElements.DisplayName = $DisplayName
        $manifest.Save((Join-Path $staging.FullName 'AppxManifest.xml'))

        # Keep the Store executable out of the GitHub release paths.
        $oldTarget = $env:CARGO_TARGET_DIR
        $env:CARGO_TARGET_DIR = Join-Path (Get-Location).Path 'src-tauri/target/store-build'
        try {
            corepack pnpm tauri build --ci --no-bundle --target x86_64-pc-windows-msvc --config scripts/windows-store/tauri.json
            if ($LASTEXITCODE) { throw "Building Undertone failed (exit $LASTEXITCODE)." }
            $exe = Get-Item -LiteralPath "$env:CARGO_TARGET_DIR/x86_64-pc-windows-msvc/release/Undertone.exe"
        } finally {
            $env:CARGO_TARGET_DIR = $oldTarget
        }
        if ($exe.VersionInfo.ProductName -ne 'Undertone' -or $exe.VersionInfo.ProductVersion -ne $config.version) {
            throw 'The executable metadata does not match tauri.conf.json.'
        }
        Copy-Item -LiteralPath $exe.FullName -Destination $staging.FullName
        $assets = New-Item -ItemType Directory -Path (Join-Path $staging.FullName 'Assets')
        foreach ($name in @('Square150x150Logo.png', 'Square44x44Logo.png', 'StoreLogo.png')) {
            Copy-Item -LiteralPath "src-tauri/icons/$name" -Destination $assets.FullName
        }

        New-Item -ItemType Directory -Path $output -Force | Out-Null
        $package = Join-Path $output "Undertone_$($msixVersion)_x64.msix"
        & $makeAppx pack /d $staging.FullName /p $package /o
        if ($LASTEXITCODE) { throw "MakeAppx pack failed (exit $LASTEXITCODE)." }
        Write-Host "Created $package"
    } finally {
        $resolved = Get-Item -LiteralPath $staging.FullName
        if ($resolved.Parent.FullName -eq $temp.FullName -and $resolved.Name -like 'undertone-store-*' -and !$resolved.LinkType) {
            Remove-Item -LiteralPath $resolved.FullName -Recurse -Force
        }
    }
} finally {
    Pop-Location
}
