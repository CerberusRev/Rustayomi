import { readFile, writeFile } from "node:fs/promises";

const path = new URL("../src-tauri/gen/android/build.gradle.kts", import.meta.url);
const gradle = await readFile(path, "utf8");
const kotlin = /org\.jetbrains\.kotlin:kotlin-gradle-plugin:[^"]+/;
if (!kotlin.test(gradle)) throw new Error("Could not locate the Kotlin plugin in the generated Android project.");
await writeFile(path, gradle.replace(kotlin, "org.jetbrains.kotlin:kotlin-gradle-plugin:2.3.21"));
