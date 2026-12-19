# Tetsuyomi for Android

The Android preview starts with an empty **Sources** screen. Paste an extension
repository URL to import its catalog. The app supports Keiyoushi's JSON index and
resolves its published `index.pb` URL to the companion `index.json`.

1. Open a catalog entry and tap **Install** to download the extension into Tetsuyomi.
2. Under **Installed extensions**, review the APK certificate fingerprint and tap
   **Trust signer**. Extensions run inside the app and can access its app data.
3. **Enable** each source you want to use, then tap **Browse** for that source.
   Open a title to read its chapters, save it to the library, or download it for offline reading.

The host supports Tachiyomi API 1.4 and 1.6 HTTP catalog sources. Individual extensions
can require a newer Android version or additional host APIs and source sites can require
an interactive browser challenge.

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
node scripts/prepare-android.mjs
npm run tauri -- android build --ci --debug --apk true --split-per-abi --target aarch64
```

The APK is under `src-tauri/gen/android/app/build/outputs/apk/`.
