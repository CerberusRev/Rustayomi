# Rustayomi for Android

This preview searches MangaDex, lists English chapters hosted on MangaDex, and
opens a single-page reader. The app saves the last page you reach in each chapter
and offers to resume your most recent chapter on the home screen.

Download the ARM64 debug APK from a successful **Android APK** Actions run, unzip
the artifact, then open the APK on your Android 7.0+ ARM64 device to install it.
GitHub-hosted debug builds may use different signing keys between runs. An existing
installation signed with another key must be uninstalled before installing, which
also clears locally saved reading progress.

To build locally, install Node.js, Rust with the `aarch64-linux-android` target,
JDK 17, Android SDK and NDK, and set `ANDROID_HOME` and `NDK_HOME`. From this directory:

```sh
npx --yes @tauri-apps/cli@2.9.6 android init --ci
npx --yes @tauri-apps/cli@2.9.6 android build --ci --debug --apk true --target aarch64
```

The APK is under `src-tauri/gen/android/app/build/outputs/apk/`.
