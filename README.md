![Mega Boom Blaster Visualizer](docs/images/screenshot.png)

# Mega Boom Blaster Visualizer

An Android music visualizer recreating the display seen in the intro of **Need for Speed: Underground (2003)**, built with a portable Rust core and a small Kotlin/OpenGL ES 2 adapter.

- 12 independent bands or 6 mirrored bands, with bass inside or outside.
- Adjustable smoothing, sensitivity, band balance and bass-driven lower display.
- Editable captions, system media volume display
- Immersive landscape display; tap the invisible top-right corner to open settings.

Audio comes from Android's `Visualizer` effect and requires audio permission.
Global audio capture depends on the device firmware and player; some head units expose neither their radio input nor their hardware volume to Android.

**Android 7 is the only currently implemented platform target.** Support for newer Android versions has not been implemented yet and requires further platform work.
The project currently contains the Rust core, its Android integration using OpenGL ES 2, and the Android app built as an APK.
The Rust core is designed to be reused across platforms; other platforms need their own audio, window and rendering adapters.
No Linux, desktop or browser app is included yet.

## Build

Install JDK 21, the Android SDK (platform 34, Build Tools 34.0.0 and 36.0.0),
NDK **27.2.12479018**, and stable Rust with both Android targets:

```sh
rustup target add armv7-linux-androideabi aarch64-linux-android
export ANDROID_HOME="/path/to/Android/sdk"
cd android
./gradlew assembleDebug
```

Gradle builds Rust automatically. The debug APK is in `android/build/outputs/apk/debug/`.
Alternatively, set `sdk.dir` in the ignored `android/local.properties`.
The shell build scripts support macOS and Linux; Windows users can use WSL.

## Source

- `native/boom-core/` — audio analysis, dynamics, animation, geometry and vector text.
- `native/boom-android/` — JNI adapter written in Rust.
- `android/` — audio capture, lifecycle, settings and OpenGL rendering.
- `branding/` — editable icon and asset generator.

## License

[MIT](LICENSE), with [third-party font and JNI notices](THIRD_PARTY_NOTICES.md).
