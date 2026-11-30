# Windows code signing policy

The Windows release workflow signs `Undertone.exe` before packaging the EXE and MSI installers. It then signs both installers and checks their signatures with Windows. Undertone verifies updates using its own updater key.

Once approved, the project will use [free code signing provided by SignPath.io](https://about.signpath.io/), with a certificate by [SignPath Foundation](https://signpath.org/). The project maintainer [giorgigorokhovi17](https://github.com/giorgigorokhovi17) owns the repository, reviews changes, and approves Windows signing requests. [Undertone's privacy and network information](../README.md#disclaimer) describes when the app contacts other services.

## Set up SignPath

1. Apply for SignPath Foundation signing with the [Undertone source repository](https://github.com/giorgigorokhovi17/resonance). After approval, connect the repository as a trusted GitHub build source and configure a release signing policy with approval.
2. In the SignPath project, add artifact configurations named `windows-application` and `windows-installers` using the corresponding XML files in [scripts/windows-signing](../scripts/windows-signing).
3. In GitHub Actions, set the `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG`, and `SIGNPATH_SIGNING_POLICY_SLUG` repository variables. Add the signing token as the `SIGNPATH_API_TOKEN` repository secret.

## Publish a signed Windows release

1. Bump the Windows version in `package.json`, `src-tauri/tauri.conf.json`, and the Cargo workspace version and lockfile.
2. Run **Windows installer signing** on the default branch with signing enabled. Approve the SignPath requests for the executable and the installers, then download the `undertone-windows-signed` artifact.
3. On Windows, check out the same version and run the command below with the existing local updater key. It checks Authenticode and creates `latest.json` using the signature of the final setup EXE.

   ```powershell
   ./scripts/release.ps1 -SignedInstallerDirectory "C:/path/to/undertone-windows-signed" -Notes "Release notes"
   ```

4. Publish a Windows release with the signed EXE, optional signed MSI, and `latest.json`.
