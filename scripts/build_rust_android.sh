#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
RUST_DIR="$ROOT_DIR/rust_core"
JNI_LIBS_DIR="$ROOT_DIR/app/src/main/jniLibs"

ANDROID_SDK_DIR="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-/opt/android-sdk}}"
PREFERRED_NDK="$ANDROID_SDK_DIR/ndk/28.2.13676358"

if [[ -n "${ANDROID_NDK_HOME:-}" && -d "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin" ]]; then
    NDK_DIR="$ANDROID_NDK_HOME"
elif [[ -d "$PREFERRED_NDK/toolchains/llvm/prebuilt/linux-x86_64/bin" ]]; then
    NDK_DIR="$PREFERRED_NDK"
else
    NDK_DIR="$(find "$ANDROID_SDK_DIR/ndk" -maxdepth 1 -mindepth 1 -type d 2>/dev/null | sort -V | tail -n 1 || true)"
fi

if [[ -z "${NDK_DIR:-}" || ! -d "$NDK_DIR/toolchains/llvm/prebuilt/linux-x86_64/bin" ]]; then
    echo "ERROR: Android NDK LLVM toolchain not found under $ANDROID_SDK_DIR/ndk" >&2
    exit 1
fi

TOOLCHAIN_BIN="$NDK_DIR/toolchains/llvm/prebuilt/linux-x86_64/bin"
ARM64_LINKER="$TOOLCHAIN_BIN/aarch64-linux-android24-clang"
ARMV7_LINKER="$TOOLCHAIN_BIN/armv7a-linux-androideabi24-clang"
LLVM_AR="$TOOLCHAIN_BIN/llvm-ar"
LLVM_STRIP="$TOOLCHAIN_BIN/llvm-strip"

for tool in "$ARM64_LINKER" "$ARMV7_LINKER" "$LLVM_AR" "$LLVM_STRIP"; do
    if [[ ! -x "$tool" ]]; then
        echo "ERROR: Required NDK tool missing or not executable: $tool" >&2
        exit 1
    fi
done

if [[ ! -f "$RUST_DIR/Cargo.toml" ]]; then
    echo "ERROR: Rust crate manifest not found at $RUST_DIR/Cargo.toml" >&2
    exit 1
fi

echo "Using Android NDK toolchain: $TOOLCHAIN_BIN"

unset RUSTFLAGS
export PATH="$TOOLCHAIN_BIN:$PATH"

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ARM64_LINKER"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_AR="$LLVM_AR"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
export CC_aarch64_linux_android="$ARM64_LINKER"
export AR_aarch64_linux_android="$LLVM_AR"

export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$ARMV7_LINKER"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_AR="$LLVM_AR"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
export CC_armv7_linux_androideabi="$ARMV7_LINKER"
export AR_armv7_linux_androideabi="$LLVM_AR"

echo "==> Building calcular_core (release) for aarch64-linux-android (arm64-v8a)..."
cargo build --release --manifest-path "$RUST_DIR/Cargo.toml" --target aarch64-linux-android

echo "==> Building calcular_core (release) for armv7-linux-androideabi (armeabi-v7a)..."
cargo build --release --manifest-path "$RUST_DIR/Cargo.toml" --target armv7-linux-androideabi

mkdir -p "$JNI_LIBS_DIR/arm64-v8a" "$JNI_LIBS_DIR/armeabi-v7a"

ARM64_OUT="$JNI_LIBS_DIR/arm64-v8a/libcalcular_core.so"
ARMV7_OUT="$JNI_LIBS_DIR/armeabi-v7a/libcalcular_core.so"

cp "$RUST_DIR/target/aarch64-linux-android/release/libcalcular_core.so" "$ARM64_OUT"
cp "$RUST_DIR/target/armv7-linux-androideabi/release/libcalcular_core.so" "$ARMV7_OUT"

echo "==> Stripping symbols with llvm-strip..."
"$LLVM_STRIP" "$ARM64_OUT"
"$LLVM_STRIP" "$ARMV7_OUT"

echo "==> Built Android JNI libraries:"
ls -lh "$ARM64_OUT" "$ARMV7_OUT"
