# Rustayomi for Android

This preview searches MangaDex, lists English chapters hosted on MangaDex, and
opens a single-page reader. The app saves the last page you reach in each chapter
and offers to resume your most recent chapter on the home screen.

Open a manga in **Browse** and tap **Add to library** to save it on this device.
Use **Download** beside a chapter to queue it while online. Completed chapters
appear in **Downloads** and can be opened there offline. Use **Delete** beside a
downloaded chapter to free its storage. The app must stay open to finish queued
downloads. If it closes during a download, queue that chapter again.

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
