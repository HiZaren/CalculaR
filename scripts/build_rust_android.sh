#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
RUST_DIR="$ROOT_DIR/rust_core"
JNI_LIBS_DIR="$ROOT_DIR/app/src/main/jniLibs"

BUILD_X86_64="${BUILD_X86_64:-0}"

usage() {
    cat <<'EOF'
Usage: build_rust_android.sh [OPTIONS]

Compiles and strips libcalcular_core.so for Android ABIs (arm64-v8a and armeabi-v7a by default).

Options:
  --with-x86_64   Also build for x86_64-linux-android (Android emulators)
  --all-abis      Build all supported ABIs (arm64-v8a, armeabi-v7a, x86_64)
  -h, --help      Show this help message

Environment variables:
  BUILD_X86_64=1  Equivalent to --with-x86_64
  ANDROID_HOME / ANDROID_SDK_ROOT / ANDROID_NDK_HOME
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --with-x86_64|--all-abis)
            BUILD_X86_64=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "ERROR: Unknown argument: $1" >&2
            usage >&2
            exit 1
            ;;
    esac
done

BUILD_X86_64_NORM="$(printf '%s' "$BUILD_X86_64" | tr '[:upper:]' '[:lower:]')"
case "$BUILD_X86_64_NORM" in
    1|true|yes)
        BUILD_X86_64=1
        ;;
    0|false|no|"")
        BUILD_X86_64=0
        ;;
    *)
        echo "ERROR: Invalid BUILD_X86_64 value: $BUILD_X86_64 (expected 0/1/true/false)" >&2
        exit 1
        ;;
esac

HOST_OS="$(uname -s)"
HOST_ARCH="$(uname -m)"

case "$HOST_OS" in
    Linux)
        HOST_TAG="linux-x86_64"
        ;;
    Darwin)
        if [[ "$HOST_ARCH" == "arm64" ]]; then
            HOST_TAG="darwin-arm64"
        else
            HOST_TAG="darwin-x86_64"
        fi
        ;;
    *)
        echo "ERROR: Unsupported host OS: $HOST_OS ($HOST_ARCH)" >&2
        exit 1
        ;;
esac

find_toolchain_bin() {
    local ndk="$1"
    local base="$ndk/toolchains/llvm/prebuilt"
    if [[ -d "$base/$HOST_TAG/bin" ]]; then
        echo "$base/$HOST_TAG/bin"
        return 0
    fi
    if [[ "$HOST_TAG" == "darwin-arm64" && -d "$base/darwin-x86_64/bin" ]]; then
        echo "$base/darwin-x86_64/bin"
        return 0
    fi
    return 1
}

if [[ -n "${ANDROID_HOME:-}" ]]; then
    ANDROID_SDK_DIR="$ANDROID_HOME"
elif [[ -n "${ANDROID_SDK_ROOT:-}" ]]; then
    ANDROID_SDK_DIR="$ANDROID_SDK_ROOT"
elif [[ "$HOST_OS" == "Darwin" && -d "$HOME/Library/Android/sdk" ]]; then
    ANDROID_SDK_DIR="$HOME/Library/Android/sdk"
else
    ANDROID_SDK_DIR="/opt/android-sdk"
fi

PREFERRED_NDK="$ANDROID_SDK_DIR/ndk/28.2.13676358"
NDK_ENV="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}"
NDK_DIR=""
TOOLCHAIN_BIN=""

if printf '1\n2\n' | sort -V >/dev/null 2>&1; then
    SORT_CMD=(sort -V)
else
    SORT_CMD=(sort)
fi

if [[ -n "$NDK_ENV" ]] && TOOLCHAIN_BIN="$(find_toolchain_bin "$NDK_ENV")"; then
    NDK_DIR="$NDK_ENV"
elif TOOLCHAIN_BIN="$(find_toolchain_bin "$PREFERRED_NDK")"; then
    NDK_DIR="$PREFERRED_NDK"
else
    CANDIDATE_NDK="$(find "$ANDROID_SDK_DIR/ndk" -maxdepth 1 -mindepth 1 -type d 2>/dev/null | "${SORT_CMD[@]}" | tail -n 1 || true)"
    if [[ -n "$CANDIDATE_NDK" ]] && TOOLCHAIN_BIN="$(find_toolchain_bin "$CANDIDATE_NDK")"; then
        NDK_DIR="$CANDIDATE_NDK"
    fi
fi

if [[ -z "$NDK_DIR" || -z "$TOOLCHAIN_BIN" ]]; then
    echo "ERROR: Android NDK LLVM toolchain ($HOST_TAG) not found under $ANDROID_SDK_DIR/ndk" >&2
    exit 1
fi

ARM64_LINKER="$TOOLCHAIN_BIN/aarch64-linux-android24-clang"
ARMV7_LINKER="$TOOLCHAIN_BIN/armv7a-linux-androideabi24-clang"
X86_64_LINKER="$TOOLCHAIN_BIN/x86_64-linux-android24-clang"
LLVM_AR="$TOOLCHAIN_BIN/llvm-ar"
LLVM_STRIP="$TOOLCHAIN_BIN/llvm-strip"

REQUIRED_TOOLS=("$ARM64_LINKER" "$ARMV7_LINKER" "$LLVM_AR" "$LLVM_STRIP")
if [[ "$BUILD_X86_64" == "1" ]]; then
    REQUIRED_TOOLS+=("$X86_64_LINKER")
fi

for tool in "${REQUIRED_TOOLS[@]}"; do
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
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,--gc-sections -C link-arg=-Wl,--icf=safe"
export CC_aarch64_linux_android="$ARM64_LINKER"
export AR_aarch64_linux_android="$LLVM_AR"

export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$ARMV7_LINKER"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_AR="$LLVM_AR"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_RUSTFLAGS="-C link-arg=-Wl,--gc-sections -C link-arg=-Wl,--icf=safe"
export CC_armv7_linux_androideabi="$ARMV7_LINKER"
export AR_armv7_linux_androideabi="$LLVM_AR"

if [[ "$BUILD_X86_64" == "1" ]]; then
    export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$X86_64_LINKER"
    export CARGO_TARGET_X86_64_LINUX_ANDROID_AR="$LLVM_AR"
    export CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,--gc-sections -C link-arg=-Wl,--icf=safe"
    export CC_x86_64_linux_android="$X86_64_LINKER"
    export AR_x86_64_linux_android="$LLVM_AR"
fi

echo "==> Building calcular_core (release) for aarch64-linux-android (arm64-v8a)..."
cargo build --release --manifest-path "$RUST_DIR/Cargo.toml" --target aarch64-linux-android

echo "==> Building calcular_core (release) for armv7-linux-androideabi (armeabi-v7a)..."
cargo build --release --manifest-path "$RUST_DIR/Cargo.toml" --target armv7-linux-androideabi

mkdir -p "$JNI_LIBS_DIR/arm64-v8a" "$JNI_LIBS_DIR/armeabi-v7a"

ARM64_OUT="$JNI_LIBS_DIR/arm64-v8a/libcalcular_core.so"
ARMV7_OUT="$JNI_LIBS_DIR/armeabi-v7a/libcalcular_core.so"

cp "$RUST_DIR/target/aarch64-linux-android/release/libcalcular_core.so" "$ARM64_OUT"
cp "$RUST_DIR/target/armv7-linux-androideabi/release/libcalcular_core.so" "$ARMV7_OUT"

BUILT_LIBS=("$ARM64_OUT" "$ARMV7_OUT")

if [[ "$BUILD_X86_64" == "1" ]]; then
    echo "==> Building calcular_core (release) for x86_64-linux-android (x86_64)..."
    cargo build --release --manifest-path "$RUST_DIR/Cargo.toml" --target x86_64-linux-android
    mkdir -p "$JNI_LIBS_DIR/x86_64"
    X86_64_OUT="$JNI_LIBS_DIR/x86_64/libcalcular_core.so"
    cp "$RUST_DIR/target/x86_64-linux-android/release/libcalcular_core.so" "$X86_64_OUT"
    BUILT_LIBS+=("$X86_64_OUT")
fi

echo "==> Stripping symbols with llvm-strip..."
for lib in "${BUILT_LIBS[@]}"; do
    "$LLVM_STRIP" "$lib"
done

echo "==> Built Android JNI libraries:"
ls -lh "${BUILT_LIBS[@]}"
