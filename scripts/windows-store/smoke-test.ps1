# For a disposable CI runner. Trusts a test certificate while the smoke test runs.
$ErrorActionPreference = 'Stop'
$sdkBin = Join-Path ([Environment]::GetEnvironmentVariable('ProgramFiles(x86)')) 'Windows Kits\10\bin'
$signTool = Get-ChildItem "$sdkBin\*\x64\signtool.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending |
    Select-Object -First 1 -ExpandProperty FullName
$unsigned = @(Get-ChildItem -LiteralPath 'src-tauri/target/store' -Filter '*.msix')
if ($unsigned.Count -ne 1) { throw 'Expected one MSIX to test.' }

$folder = New-Item -ItemType Directory -Path (Join-Path $env:RUNNER_TEMP 'undertone-store-smoke')
$signed = Join-Path $folder.FullName 'Undertone.Test.msix'
$cer = Join-Path $folder.FullName 'Undertone.Test.cer'
Copy-Item -LiteralPath $unsigned[0].FullName -Destination $signed
$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Undertone Test' -CertStoreLocation Cert:\CurrentUser\My
try {
    Export-Certificate -Cert $cert -FilePath $cer | Out-Null
    Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
    & $signTool sign /sha1 $cert.Thumbprint /fd SHA256 $signed
    if ($LASTEXITCODE) { throw "SignTool failed (exit $LASTEXITCODE)." }

    Add-AppxPackage -Path $signed
    $package = Get-AppxPackage -Name 'Undertone.Test'
    if (!$package -or $package.Status -ne 'Ok') { throw 'Windows did not register the test package.' }

    # Activate by application ID so Windows launches the installed package.
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class StoreSmokeTest
{
    [ComImport, Guid("2e941141-7f97-4756-ba1d-9decde894a3d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IApplicationActivationManager
    {
        void ActivateApplication([MarshalAs(UnmanagedType.LPWStr)] string appId,
            [MarshalAs(UnmanagedType.LPWStr)] string arguments, uint options, out int processId);
    }

    public static int Activate(string appId)
    {
        var clsid = new Guid("45ba127d-10a8-46ea-8ab7-56ea9078943c");
        var manager = (IApplicationActivationManager)Activator.CreateInstance(Type.GetTypeFromCLSID(clsid));
        int processId;
        manager.ActivateApplication(appId, "", 0, out processId);
        return processId;
    }
}
'@
    $process = Get-Process -Id ([StoreSmokeTest]::Activate("$($package.PackageFamilyName)!Undertone"))
    try {
        for ($i = 0; $i -lt 30; $i++) {
            Start-Sleep -Seconds 1
            $process.Refresh()
            if ($process.HasExited) { throw "Undertone exited during startup with code $($process.ExitCode)." }
            if ($process.MainWindowTitle -eq 'Undertone') { break }
        }
        if ($process.MainWindowTitle -ne 'Undertone') { throw 'The packaged app did not open its main window.' }
        Write-Host 'The MSIX installed and Undertone opened its main window.'
    } finally {
        if (!$process.HasExited) { Stop-Process -InputObject $process }
    }
} finally {
    Get-AppxPackage -Name 'Undertone.Test' | Remove-AppxPackage -ErrorAction Continue
    Remove-Item -LiteralPath "Cert:\LocalMachine\TrustedPeople\$($cert.Thumbprint)" -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $cert.PSPath -ErrorAction SilentlyContinue
}
