import { cp, mkdir, readFile, writeFile } from "node:fs/promises";

const project = new URL("../src-tauri/gen/android/", import.meta.url);
const rootPath = new URL("build.gradle.kts", project);
const kotlinDependency = /org\.jetbrains\.kotlin:kotlin-gradle-plugin:[^"]+/;
const projectRepositories = /allprojects \{\r?\n    repositories \{/;
const injektRepository = '        maven("https://jitpack.io") { content { includeGroup("com.github.null2264.injekt") } }';
let root = await readFile(rootPath, "utf8");
if (!kotlinDependency.test(root) || !projectRepositories.test(root)) {
  throw new Error("The generated Android Gradle project has an unexpected layout.");
}
root = root.replace(kotlinDependency, "org.jetbrains.kotlin:kotlin-gradle-plugin:2.3.21");
if (!root.includes(injektRepository)) {
  root = root.replace(projectRepositories, match => `${match}\n${injektRepository}`);
}
await writeFile(rootPath, root);

const appPath = new URL("app/build.gradle.kts", project);
const legacyOptions = /\n\s*kotlinOptions\s*\{\s*jvmTarget\s*=\s*"1\.8"\s*\}/;
const compilerOptions = `kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_1_8)
    }
}`;
const packaging = `android {
    packaging.resources.excludes.add("META-INF/versions/9/OSGI-INF/MANIFEST.MF")
}`;
let app = await readFile(appPath, "utf8");
if (legacyOptions.test(app)) app = `${app.replace(legacyOptions, "")}\n${compilerOptions}\n`;
else if (!app.includes(compilerOptions)) throw new Error("Could not migrate the generated Android Kotlin options.");
if (!app.includes(packaging)) app += `\n${packaging}\n`;
await writeFile(appPath, app);

// Sync Tetsuyomi app launcher icons and adaptive icon resources into generated Android project.
const iconsSrc = new URL("../src-tauri/icons/android/", import.meta.url);
const resDir = new URL("app/src/main/res/", project);
await cp(iconsSrc, resDir, { recursive: true, force: true });

const anydpiDir = new URL("mipmap-anydpi-v26/", resDir);
await mkdir(anydpiDir, { recursive: true });
const adaptiveIconXml = `<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
  <background android:drawable="@color/ic_launcher_background"/>
  <foreground android:drawable="@mipmap/ic_launcher_foreground"/>
</adaptive-icon>
`;
await writeFile(new URL("ic_launcher.xml", anydpiDir), adaptiveIconXml);
await writeFile(new URL("ic_launcher_round.xml", anydpiDir), adaptiveIconXml);

const manifestPath = new URL("app/src/main/AndroidManifest.xml", project);
let manifest = await readFile(manifestPath, "utf8");
if (!manifest.includes('android:roundIcon=')) {
  manifest = manifest.replace(
    'android:icon="@mipmap/ic_launcher"',
    'android:icon="@mipmap/ic_launcher"\n        android:roundIcon="@mipmap/ic_launcher_round"'
  );
  await writeFile(manifestPath, manifest);
}
