# Keep JNI bridge class and all native method signatures for libcalcular_core.so
# (Rust exports C-ABI symbols Java_com_calcular_app_RustEngine_*).
-keep class com.calcular.app.RustEngine {
    native <methods>;
}

# Preserve source file and line numbers in stack traces for diagnostics.
-keepattributes SourceFile,LineNumberTable
