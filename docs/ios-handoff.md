# Undertone on iOS

The `codex/ios-port` branch starts from the Android 0.7.26 release. It selects
the shared mobile interface on iPhone and iPad, separates the Android JNI
bridges from the iOS build, and adds iOS-specific Tauri configuration. The
Xcode project and simulator build still need to be generated and verified on a
Mac. The current iOS configuration has no audio output or native library
import yet.

## First run on Apple Silicon

Open the cloned repository as a local project in Codex on the Mac. Install
full Xcode and an iOS simulator runtime, then open Xcode once to complete its
setup. The project also needs Node.js with Corepack, stable Rust, CMake, and
CocoaPods. See [Tauri's iOS prerequisites](https://v2.tauri.app/start/prerequisites/#ios).

From the repository root on macOS:

```sh
rustup target add aarch64-apple-ios-sim aarch64-apple-ios
corepack pnpm install --frozen-lockfile
corepack pnpm tauri ios init
CMAKE="$(command -v cmake)" corepack pnpm tauri ios dev
```

The `CMAKE` override is needed because the repository's Cargo configuration
defaults to the Windows Visual Studio CMake path. Choose an iPhone simulator
and confirm that Songs, Playlists, Search, and the bottom navigation load.
Check the bottom inset, the keyboard in Search, and iPad layout in Simulator
before choosing any layout changes. Run `corepack pnpm typecheck` and record the
actual simulator results in the handoff.

## First playable beta

1. Add a native iOS audio output behind `core/src/audio/output*` and connect it
   to the existing decoder and playback engine. Verify play, pause and seek
   with a generated or locally owned audio file.
2. Add the iOS Files picker and an app-owned library directory. Copy selected
   audio into that directory while the picker grants access, leaving the
   original files alone. Verify scanning and library persistence after restart.
3. Add iOS audio session handling for background playback, interruptions and
   route changes, then add Lock Screen controls. Exercise these on an iPhone.
4. Bring over file sync and other source integrations after the local player
   works. Keep the home-network sync permissions and the existing restrictions
   on downloads from `AGENTS.md`.
5. Set up signing in Xcode with the owner's Apple Developer team. Build and
   test a signed device build before uploading it to App Store Connect.
   Keep signing credentials outside the repo. Follow
   [Tauri's App Store guide](https://v2.tauri.app/distribute/app-store/#ios-1)
   and [Apple's TestFlight guide](https://developer.apple.com/testflight/).
