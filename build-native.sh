#!/bin/sh
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
. "$ROOT/tools/android-env.sh"
NDK=${ANDROID_NDK_HOME:-$SDK/ndk/27.2.12479018}
case "$(uname -s)" in
    Darwin) HOST_TAG=darwin-x86_64 ;;
    Linux) HOST_TAG=linux-x86_64 ;;
    *) echo "Set up the Android NDK toolchain for this host." >&2; exit 1 ;;
esac
TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/$HOST_TAG/bin"
CARGO_BIN=${CARGO_BIN:-cargo}
[ -x "$TOOLCHAIN/llvm-strip" ] || { echo "Install Android NDK 27.2.12479018 or set ANDROID_NDK_HOME." >&2; exit 1; }
# Encoded flags preserve spaces in checkout paths. Remap panic/source paths too.
separator=$(printf '\037')
flags=${CARGO_ENCODED_RUSTFLAGS:-}
if [ -z "$flags" ]; then
    set -f
    for flag in ${RUSTFLAGS:-}; do flags="${flags:+$flags$separator}$flag"; done
    set +f
fi
flags="${flags:+$flags$separator}--remap-path-prefix=$ROOT=."
flags="$flags$separator-C${separator}link-arg=-Wl,-z,max-page-size=16384"
flags="$flags$separator-C${separator}link-arg=-Wl,--no-undefined"
build_one() {
    target=$1
    abi=$2
    compiler=$3
    linker_key=$4
    env "$linker_key=$TOOLCHAIN/$compiler" \
        CARGO_ENCODED_RUSTFLAGS="$flags" \
        "$CARGO_BIN" build --manifest-path "$ROOT/native/boom-android/Cargo.toml" --release --target "$target" --locked
    mkdir -p "$ROOT/android/src/main/jniLibs/$abi"
    cp "$ROOT/native/boom-android/target/$target/release/libboom.so" "$ROOT/android/src/main/jniLibs/$abi/libboom.so"
    "$TOOLCHAIN/llvm-strip" --strip-unneeded "$ROOT/android/src/main/jniLibs/$abi/libboom.so"
}
build_one armv7-linux-androideabi armeabi-v7a armv7a-linux-androideabi23-clang CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER
build_one aarch64-linux-android arm64-v8a aarch64-linux-android23-clang CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER
