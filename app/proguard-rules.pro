# Keep JNI bridge class and all native method signatures for libcalcular_core.so
# (Rust exports C-ABI symbols Java_com_calcular_app_RustEngine_*).
-keep class com.calcular.app.RustEngine {
    native <methods>;
}

# Keep standard Android View constructors in case custom views are instantiated via reflection.
-keep public class * extends android.view.View {
    public <init>(android.content.Context);
    public <init>(android.content.Context, android.util.AttributeSet);
    public <init>(android.content.Context, android.util.AttributeSet, int);
}

# Keep enum values()/valueOf() methods for app enums (e.g., AppTheme).
-keepclassmembers enum com.calcular.app.** {
    public static **[] values();
    public static ** valueOf(java.lang.String);
}

# Preserve source file and line numbers in stack traces for diagnostics.
-keepattributes SourceFile,LineNumberTable
