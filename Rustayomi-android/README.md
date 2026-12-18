# Rustayomi for Android

The Android preview starts with an empty **Sources** screen. Paste an extension
repository URL to import its catalog. The app supports Keiyoushi's JSON index and
resolves its published `index.pb` URL to the companion `index.json`.
Open an extension entry to download its APK in the browser or save individual
sources to a shortlist. Extension browsing and reading require the Android
extension runner, which is still pending.

The **Library** and **Downloads** screens keep existing local entries. Previously
downloaded chapters can still be read offline, and the app saves the last page
you reach in each chapter. Use **Delete** beside a download to free its storage.

Download the ARM64 debug APK from a successful **Android APK** Actions run, unzip
the artifact, then open the APK on your Android 7.0+ ARM64 device to install it.
GitHub-hosted debug builds may use different signing keys between runs. An existing
installation signed with another key must be uninstalled before installing, which
also clears the library, downloaded chapters, and saved reading progress.

To build locally, install Node.js, Rust with the `aarch64-linux-android` target,
JDK 17, Android SDK and NDK, and set `ANDROID_HOME` and `NDK_HOME`. From this directory:

```sh
npm ci
npm run tauri -- android init --ci
npm run tauri -- android build --ci --debug --apk true --target aarch64
```

The APK is under `src-tauri/gen/android/app/build/outputs/apk/`.
