# Builds a local Windows release or prepares signed Windows installers for publication.
#
#   1. Bump "version" in src-tauri/tauri.conf.json (and package.json / Cargo.toml to match).
#   2. Run the Windows signing workflow and download its verified installer artifact.
#      ./scripts/release.ps1 -SignedInstallerDirectory <path> -Notes "What's new"
#   3. Create a GitHub release tagged v<version> and upload the files this script prints.
#
# The private signing key lives outside the project ($env:USERPROFILE\.tauri\resonance-updater.key).
# Never share or commit it; without it you can't publish updates that existing installs accept.
param(
    [string]$Notes = "",
    [string]$KeyPath = "$env:USERPROFILE\.tauri\resonance-updater.key",
    [string]$SignedInstallerDirectory
)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$conf = Get-Content "$root\src-tauri\tauri.conf.json" -Raw | ConvertFrom-Json
$version = $conf.version
$endpoint = $conf.plugins.updater.endpoints[0]
if ($endpoint -notmatch "github\.com/([^/]+)/([^/]+)/releases") { throw "Set plugins.updater.endpoints in tauri.conf.json to your GitHub repo first." }
if ($Matches[1] -eq "YOUR_GITHUB_USERNAME") { throw "Replace YOUR_GITHUB_USERNAME in tauri.conf.json (plugins.updater.endpoints) with your GitHub user name." }
$repo = "$($Matches[1])/$($Matches[2])"
if (-not (Test-Path -LiteralPath $KeyPath -PathType Leaf)) { throw "Signing key not found at $KeyPath" }
$KeyPath = (Resolve-Path -LiteralPath $KeyPath).Path

if ($SignedInstallerDirectory) {
    $bundle = (Get-Item -LiteralPath $SignedInstallerDirectory).FullName
    $setup = Get-Item -LiteralPath (Join-Path $bundle "Undertone_${version}_x64-setup.exe")
    $msi = Get-Item -LiteralPath (Join-Path $bundle "Undertone_${version}_x64_en-US.msi")
    if ($setup.VersionInfo.ProductName -ne $conf.productName -or $setup.VersionInfo.ProductVersion -ne $version) {
        throw "The NSIS installer must contain $($conf.productName) $version."
    }
    foreach ($installer in @($setup, $msi)) {
        $authenticode = Get-AuthenticodeSignature -LiteralPath $installer.FullName
        if ($authenticode.Status -ne 'Valid') {
            throw "Windows does not trust the Authenticode signature on $($installer.Name): $($authenticode.Status)."
        }
    }

    # The updater must verify the final installer bytes, including the Authenticode signature.
    Push-Location $root
    try {
        corepack pnpm tauri signer sign --private-key-path $KeyPath --password= --app-version $version $setup.FullName
        if ($LASTEXITCODE) { throw "Could not sign the final installer for the updater." }
    } finally { Pop-Location }
} else {
    $env:TAURI_SIGNING_PRIVATE_KEY = $KeyPath
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
    Push-Location $root
    try { corepack pnpm tauri build; if ($LASTEXITCODE) { throw "Build failed" } } finally { Pop-Location }

    $bundle = "$root\src-tauri\target\release\bundle"
    $setup = Get-Item -LiteralPath (Join-Path $bundle "nsis\Undertone_${version}_x64-setup.exe")
    $msi = Get-Item -LiteralPath (Join-Path $bundle "msi\Undertone_${version}_x64_en-US.msi")
}
$sig = Get-Content -LiteralPath "$($setup.FullName).sig" -Raw

$feed = [ordered]@{
    version  = $version
    notes    = $Notes
    pub_date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = [ordered]@{
        "windows-x86_64" = [ordered]@{
            signature = $sig.Trim()
            url       = "https://github.com/$repo/releases/download/v$version/$($setup.Name)"
        }
    }
}
$latest = "$bundle\latest.json"
[IO.File]::WriteAllText($latest, ($feed | ConvertTo-Json -Depth 5))

Write-Host ""
if ($SignedInstallerDirectory) {
    Write-Host "Release v$version is ready. Create a GitHub release tagged v$version in $repo and upload:" -ForegroundColor Green
} else {
    Write-Host "Local build v$version is ready. Use the Windows signing workflow for a trusted GitHub release:"
}
Write-Host "  $($setup.FullName)"
Write-Host "  $latest"
Write-Host "  $($msi.FullName)  (optional, for people who prefer MSI)"
