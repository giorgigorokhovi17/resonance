# Microsoft Store build

Undertone's x64 Store edition keeps local playback, EQ, playlist file import and phone sync. It
uses a separate app data directory. Settings → Backup & restore can transfer playlists, settings
and EQ presets from the GitHub edition. Soulseek, YouTube downloads, link import and the GitHub
updater are excluded from this build. Microsoft Store delivers its updates.

Use the **Windows Store package** GitHub Actions workflow with the values from Partner Center
under **Product management → Product identity**. The workflow uploads the unsigned MSIX as an
artifact. Microsoft signs the package during Store submission. The pull request workflow uses a
test package identity and tries installation and launch on the Windows runner.

To build on Windows, install the MSVC Rust toolchain, Windows SDK and the project's usual
dependencies, then run this from the repository root with the exact Partner Center values:

```powershell
./scripts/windows-store/build.ps1 -PackageName '<Name>' -Publisher '<Publisher>' -PublisherDisplayName '<PublisherDisplayName>'
```

Pass `-DisplayName` if the reserved name differs from Undertone. The build writes to
`src-tauri/target/store`. The package version adds one to Undertone's major version because
the Store requires a nonzero first component, and uses zero for the revision (e.g. 0.7.26
becomes 1.7.26.0). The app still reports its own version.

The package needs Windows 10 build 19041 or later and the Edge WebView2 Evergreen Runtime.
It declares `runFullTrust` for the Win32 desktop app, which accesses the user's selected
music folders, uses Windows audio devices and serves phone sync on the local network when
enabled.
