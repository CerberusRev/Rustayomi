import { readFile, writeFile } from "node:fs/promises";

const project = new URL("../src-tauri/gen/android/", import.meta.url);
const rootPath = new URL("build.gradle.kts", project);
const kotlinDependency = /org\.jetbrains\.kotlin:kotlin-gradle-plugin:[^"]+/;
const projectRepositories = "allprojects {\n    repositories {";
const injektRepository = '        maven("https://jitpack.io") { content { includeGroup("com.github.null2264.injekt") } }';
let root = await readFile(rootPath, "utf8");
if (!kotlinDependency.test(root) || !root.includes(projectRepositories)) {
  throw new Error("The generated Android Gradle project has an unexpected layout.");
}
root = root.replace(kotlinDependency, "org.jetbrains.kotlin:kotlin-gradle-plugin:2.3.21");
if (!root.includes(injektRepository)) {
  root = root.replace(projectRepositories, `${projectRepositories}\n${injektRepository}`);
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
