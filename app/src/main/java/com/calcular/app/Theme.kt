package com.calcular.app

import android.content.Context
import android.content.res.AssetManager
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.media.AudioAttributes
import android.os.Build
import android.os.VibrationAttributes
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.ScaleXSpan
import android.util.TypedValue
import android.view.HapticFeedbackConstants
import android.view.View

enum class AppTheme(val key: String, val labelEs: String) {
    DARK_PURPLE("dark_purple", "Oscuro"),
    AMOLED("amoled", "AMOLED"),
    LIGHT("light", "Claro"),
    DYNAMIC("dynamic", "Dinámico");

    companion object {
        fun fromKey(key: String?): AppTheme =
            entries.firstOrNull { it.key == key } ?: DARK_PURPLE
    }
}

enum class HapticStrength(val key: String, val labelEs: String) {
    LIGHT("light", "Suave"),
    MEDIUM("medium", "Media"),
    STRONG("strong", "Fuerte");

    companion object {
        fun fromKey(key: String?): HapticStrength =
            entries.firstOrNull { it.key == key } ?: MEDIUM
    }
}

/**
 * Multi-theme Material You palette, haptics controller, typography, and lightweight drawing helpers.
 * Pure Android SDK — zero AndroidX or Compose dependencies.
 */
object Theme {
    // Active theme & global interaction settings
    var currentTheme: AppTheme = AppTheme.DARK_PURPLE
    var IS_LIGHT: Boolean = false
    var hapticsEnabled: Boolean = true
    var hapticStrength: HapticStrength = HapticStrength.MEDIUM
    var thousandsGroupingEnabled: Boolean = true

    private var cachedVibrator: Vibrator? = null
    private var primitivesChecked: Boolean = false
    private var supportsClickPrimitive: Boolean = false
    private var supportsTickPrimitive: Boolean = false
    private var cachedVibrationAttrs: Any? = null
    private var cachedAudioAttrs: AudioAttributes? = null

    // Core Surfaces
    var BG: Int = 0xFF0C0A13.toInt()
    var DISPLAY_CARD: Int = 0xFF151223.toInt()
    var DISPLAY_CARD_BOTTOM: Int = 0xFF120F1E.toInt()
    var DISPLAY_RIM: Int = 0xFF2D254A.toInt()
    var SHEET_BG: Int = 0xFF151223.toInt()
    var CARD_ELEVATED: Int = 0xFF1E1932.toInt()
    var CARD_BORDER: Int = 0xFF2E264B.toInt()
    var BACKDROP: Int = 0xB806040C.toInt()
    var DIVIDER: Int = 0xFF231D3A.toInt()

    // Key Surfaces (Touch-First v3.x)
    var SCI_KEY: Int = 0xFF1C182C.toInt()
    var SCI_KEY_RIM: Int = 0xFF2B2445.toInt()
    var NUM_KEY: Int = 0xFF27223C.toInt()
    var NUM_KEY_RIM: Int = 0xFF383157.toInt()
    var OP_KEY: Int = 0xFF302354.toInt()
    var OP_KEY_RIM: Int = 0xFF473578.toInt()
    var OP_KEY_TEXT: Int = 0xFFDFCCFF.toInt()
    var ACTION_KEY: Int = 0xFF3B1E36.toInt()
    var ACTION_KEY_RIM: Int = 0xFF562B4E.toInt()
    var ACTION_TEXT: Int = 0xFFFFB4C8.toInt()

    // Dedicated Equation & Unknown Keys
    var X_KEY_BG: Int = 0xFF2D2152.toInt()
    var X_KEY_RIM: Int = 0xFF8C66E6.toInt()
    var X_KEY_TEXT: Int = 0xFFE6D6FF.toInt()
    var EQ_KEY_BG: Int = 0xFF241B40.toInt()
    var EQ_KEY_RIM: Int = 0xFF5D469C.toInt()
    var EQ_KEY_TEXT: Int = 0xFFC5A6FF.toInt()

    // Utility Strip Pills
    var UTIL_PILL_BG: Int = 0xFF1A152B.toInt()
    var UTIL_PILL_RIM: Int = 0xFF2F264D.toInt()
    var UTIL_PILL_TEXT: Int = 0xFFCBC1E6.toInt()
    var UTIL_PILL_ACTIVE_BG: Int = 0xFF2C2050.toInt()
    var UTIL_PILL_ACTIVE_RIM: Int = 0xFF8E66E8.toInt()

    // Hero Equals / Resolver Gradient
    var EQUALS_START: Int = 0xFFA578FF.toInt()
    var EQUALS_END: Int = 0xFF7C3AED.toInt()
    var RESOLVER_START: Int = 0xFF9B6BFF.toInt()
    var RESOLVER_END: Int = 0xFF6D28D9.toInt()

    // Accents & Modes
    var ACCENT_PURPLE: Int = 0xFFB48AFF.toInt()
    var ACCENT_PURPLE_SOFT: Int = 0x2AB48AFF
    var ACCENT_PURPLE_BORDER: Int = 0x66B48AFF
    var SHIFT_GOLD: Int = 0xFFF5C469.toInt()
    var SHIFT_BG: Int = 0xFF2C2318.toInt()
    var SHIFT_BORDER: Int = 0x88F5C469.toInt()
    var SHIFT_FLASH_OVERLAY: Int = 0x4DF5C469
    var CMPLX_CYAN: Int = 0xFF7AA2F7.toInt()
    var CMPLX_BG: Int = 0xFF15203B.toInt()
    var CMPLX_BORDER: Int = 0x777AA2F7

    // Text & Math
    var TEXT_PRIMARY: Int = 0xFFF5F1FF.toInt()
    var TEXT_RESULT: Int = 0xFFF5F2FF.toInt()
    var TEXT_PREVIEW: Int = 0xFF8D84AD.toInt()
    var TEXT_SECONDARY: Int = 0xFFB2A7CC.toInt()
    var TEXT_MUTED: Int = 0xFF756A91.toInt()
    var MATH_OP: Int = 0xFFCDB4FF.toInt()
    var MATH_EQ: Int = 0xFFC5A6FF.toInt()
    var MATH_CONST: Int = 0xFFE3A8FF.toInt()
    var MATH_VAR: Int = 0xFFB48AFF.toInt()
    var ERROR_TEXT: Int = 0xFFFF8DA8.toInt()
    var ERROR_SUB: Int = 0xFFD99AA8.toInt()
    var ERROR_BG: Int = 0xFF301825.toInt()
    var ERROR_BORDER: Int = 0x88FF8DA8.toInt()

    // Input Fields (Systems & Search)
    var INPUT_BG: Int = 0xFF120E1F.toInt()
    var INPUT_BORDER: Int = 0xFF332A54.toInt()
    var INPUT_BORDER_FOCUSED: Int = 0xFFB48AFF.toInt()

    // Empty Slots & Caret
    var SLOT_IDLE_FILL: Int = 0xFF231D3A.toInt()
    var SLOT_IDLE_STROKE: Int = 0xFF6B5D94.toInt()
    var SLOT_ACTIVE_FILL: Int = 0xFF392666.toInt()
    var SLOT_ACTIVE_STROKE: Int = 0xFFB48AFF.toInt()

    // Press & Pill Surfaces
    var KEY_PRESS_OVERLAY: Int = 0x26FFFFFF
    var PILL_IDLE_BG: Int = 0xFF211C35.toInt()
    var PILL_IDLE_BORDER: Int = 0xFF352D54.toInt()
    var TOAST_BG: Int = 0xEE2B1E4A.toInt()
    var TOAST_BORDER: Int = 0x99B48AFF.toInt()

    fun apply(context: Context, theme: AppTheme) {
        currentTheme = theme
        when (theme) {
            AppTheme.DARK_PURPLE -> applyDarkPurple()
            AppTheme.AMOLED -> applyAmoled()
            AppTheme.LIGHT -> applyLight()
            AppTheme.DYNAMIC -> applyDynamic(context)
        }
    }

    internal data class HapticSpec(
        val durationMs: Long,
        val amplitude: Int,
        val noAmpDurationMs: Long,
        val primitiveScale: Float
    )

    internal fun hapticSpec(strength: HapticStrength, tier: Int): HapticSpec = when (strength) {
        HapticStrength.LIGHT -> when (tier) {
            0 -> HapticSpec(durationMs = 12L, amplitude = 105, noAmpDurationMs = 12L, primitiveScale = 0.45f)
            2 -> HapticSpec(durationMs = 28L, amplitude = 185, noAmpDurationMs = 30L, primitiveScale = 0.72f)
            else -> HapticSpec(durationMs = 18L, amplitude = 145, noAmpDurationMs = 18L, primitiveScale = 0.55f)
        }
        HapticStrength.MEDIUM -> when (tier) {
            0 -> HapticSpec(durationMs = 18L, amplitude = 165, noAmpDurationMs = 18L, primitiveScale = 0.68f)
            2 -> HapticSpec(durationMs = 38L, amplitude = 240, noAmpDurationMs = 42L, primitiveScale = 0.94f)
            else -> HapticSpec(durationMs = 25L, amplitude = 210, noAmpDurationMs = 26L, primitiveScale = 0.80f)
        }
        HapticStrength.STRONG -> when (tier) {
            0 -> HapticSpec(durationMs = 24L, amplitude = 225, noAmpDurationMs = 26L, primitiveScale = 0.90f)
            2 -> HapticSpec(durationMs = 50L, amplitude = 255, noAmpDurationMs = 58L, primitiveScale = 1.0f)
            else -> HapticSpec(durationMs = 36L, amplitude = 255, noAmpDurationMs = 38L, primitiveScale = 1.0f)
        }
    }

    private fun resolveAudioAttrs(): AudioAttributes {
        cachedAudioAttrs?.let { return it }
        val attrs = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
            .build()
        cachedAudioAttrs = attrs
        return attrs
    }

    private fun resolveVibrator(context: Context): Vibrator? {
        cachedVibrator?.let { return it }
        val appCtx = context.applicationContext ?: context
        var resolved: Vibrator? = null
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            resolved = try {
                val vm = appCtx.getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as? VibratorManager
                vm?.defaultVibrator
            } catch (_: Throwable) {
                null
            }
        }
        if (resolved == null || !resolved.hasVibrator()) {
            resolved = try {
                @Suppress("DEPRECATION")
                appCtx.getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
            } catch (_: Throwable) {
                null
            }
        }
        if (resolved != null && resolved.hasVibrator()) {
            cachedVibrator = resolved
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && !primitivesChecked) {
                primitivesChecked = true
                supportsClickPrimitive = try {
                    resolved.areAllPrimitivesSupported(VibrationEffect.Composition.PRIMITIVE_CLICK)
                } catch (_: Throwable) {
                    false
                }
                supportsTickPrimitive = try {
                    resolved.areAllPrimitivesSupported(VibrationEffect.Composition.PRIMITIVE_TICK)
                } catch (_: Throwable) {
                    false
                }
            }
            return resolved
        }
        return null
    }

    fun performHaptic(view: View, feedbackConstant: Int) {
        if (!hapticsEnabled) return
        val tier = when (feedbackConstant) {
            HapticFeedbackConstants.CLOCK_TICK -> 0
            HapticFeedbackConstants.LONG_PRESS -> 2
            else -> 1
        }
        val spec = hapticSpec(hapticStrength, tier)
        val vib = resolveVibrator(view.context)
        if (vib != null) {
            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    val effect = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && supportsClickPrimitive) {
                        val prim = if (tier == 0 && supportsTickPrimitive) {
                            VibrationEffect.Composition.PRIMITIVE_TICK
                        } else {
                            VibrationEffect.Composition.PRIMITIVE_CLICK
                        }
                        VibrationEffect.startComposition()
                            .addPrimitive(prim, spec.primitiveScale)
                            .compose()
                    } else if (vib.hasAmplitudeControl()) {
                        VibrationEffect.createOneShot(spec.durationMs, spec.amplitude)
                    } else {
                        VibrationEffect.createOneShot(spec.noAmpDurationMs, VibrationEffect.DEFAULT_AMPLITUDE)
                    }
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                        val attrs = (cachedVibrationAttrs as? VibrationAttributes)
                            ?: VibrationAttributes.Builder()
                                .setUsage(VibrationAttributes.USAGE_MEDIA)
                                .build()
                                .also { cachedVibrationAttrs = it }
                        vib.vibrate(effect, attrs)
                    } else {
                        @Suppress("DEPRECATION")
                        vib.vibrate(effect, resolveAudioAttrs())
                    }
                } else {
                    @Suppress("DEPRECATION")
                    vib.vibrate(spec.noAmpDurationMs, resolveAudioAttrs())
                }
                return
            } catch (_: Throwable) {
                // Fall back to view haptic feedback below
            }
        }
        try {
            @Suppress("DEPRECATION")
            view.performHapticFeedback(
                feedbackConstant,
                HapticFeedbackConstants.FLAG_IGNORE_VIEW_SETTING or
                    HapticFeedbackConstants.FLAG_IGNORE_GLOBAL_SETTING
            )
        } catch (_: Throwable) {
        }
    }

    /**
     * Inserts a thin visual space (`\u2009`) every 3 digits from the right in integer runs
     * of length >= 4. Leaves decimals (after `.`/`,`), exponents (after `^`/`e`/`E`),
     * and identifier suffixes untouched.
     */
    fun formatGroupedNumberString(raw: String, enabled: Boolean = thousandsGroupingEnabled): String {
        if (!enabled || raw.length < 4) return raw
        val n = raw.length
        val sb = StringBuilder(n + n / 3)
        var i = 0
        while (i < n) {
            val ch = raw[i]
            if (ch in '0'..'9') {
                val prev = if (i > 0) raw[i - 1] else '\u0000'
                val skip = prev == '.' || prev == ',' || prev == '^' || prev == '_' ||
                    prev in 'a'..'z' || prev in 'A'..'Z'
                var j = i
                while (j < n && raw[j] in '0'..'9') j++
                val len = j - i
                if (!skip && len >= 4) {
                    for (k in 0 until len) {
                        if (k > 0 && (len - k) % 3 == 0) {
                            sb.append('\u2009')
                        }
                        sb.append(raw[i + k])
                    }
                } else {
                    sb.append(raw, i, j)
                }
                i = j
            } else {
                sb.append(ch)
                i++
            }
        }
        return sb.toString()
    }

    /**
     * Renders grouped thousands using a narrow scaled space (`ScaleXSpan(0.38f)`) so the
     * gap stays crisp and compact even in monospace JetBrains Mono.
     */
    fun formatGroupedCharSequence(raw: String, enabled: Boolean = thousandsGroupingEnabled): CharSequence {
        if (!enabled) return raw
        val grouped = formatGroupedNumberString(raw, true)
        if (grouped === raw || !grouped.contains('\u2009')) return grouped
        val ssb = SpannableStringBuilder()
        for (idx in grouped.indices) {
            val ch = grouped[idx]
            if (ch == '\u2009') {
                val start = ssb.length
                ssb.append(' ')
                ssb.setSpan(ScaleXSpan(0.38f), start, start + 1, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            } else {
                ssb.append(ch)
            }
        }
        return ssb
    }

    fun withAlpha(color: Int, alpha: Int): Int =
        (color and 0x00FFFFFF) or ((alpha.coerceIn(0, 255)) shl 24)

    fun blend(colorA: Int, colorB: Int, ratio: Float): Int {
        val t = ratio.coerceIn(0f, 1f)
        val inv = 1f - t
        val a = (Color.alpha(colorA) * inv + Color.alpha(colorB) * t).toInt()
        val r = (Color.red(colorA) * inv + Color.red(colorB) * t).toInt()
        val g = (Color.green(colorA) * inv + Color.green(colorB) * t).toInt()
        val b = (Color.blue(colorA) * inv + Color.blue(colorB) * t).toInt()
        return Color.argb(a, r, g, b)
    }

    private fun applyDarkPurple() {
        IS_LIGHT = false

        BG = 0xFF0C0A13.toInt()
        DISPLAY_CARD = 0xFF151223.toInt()
        DISPLAY_CARD_BOTTOM = 0xFF120F1E.toInt()
        DISPLAY_RIM = 0xFF2D254A.toInt()
        SHEET_BG = 0xFF151223.toInt()
        CARD_ELEVATED = 0xFF1E1932.toInt()
        CARD_BORDER = 0xFF2E264B.toInt()
        BACKDROP = 0xB806040C.toInt()
        DIVIDER = 0xFF231D3A.toInt()

        SCI_KEY = 0xFF1C182C.toInt()
        SCI_KEY_RIM = 0xFF2B2445.toInt()
        NUM_KEY = 0xFF27223C.toInt()
        NUM_KEY_RIM = 0xFF383157.toInt()
        OP_KEY = 0xFF302354.toInt()
        OP_KEY_RIM = 0xFF473578.toInt()
        OP_KEY_TEXT = 0xFFDFCCFF.toInt()
        ACTION_KEY = 0xFF3B1E36.toInt()
        ACTION_KEY_RIM = 0xFF562B4E.toInt()
        ACTION_TEXT = 0xFFFFB4C8.toInt()

        X_KEY_BG = 0xFF2D2152.toInt()
        X_KEY_RIM = 0xFF8C66E6.toInt()
        X_KEY_TEXT = 0xFFE6D6FF.toInt()
        EQ_KEY_BG = 0xFF241B40.toInt()
        EQ_KEY_RIM = 0xFF5D469C.toInt()
        EQ_KEY_TEXT = 0xFFC5A6FF.toInt()

        UTIL_PILL_BG = 0xFF1A152B.toInt()
        UTIL_PILL_RIM = 0xFF2F264D.toInt()
        UTIL_PILL_TEXT = 0xFFCBC1E6.toInt()
        UTIL_PILL_ACTIVE_BG = 0xFF2C2050.toInt()
        UTIL_PILL_ACTIVE_RIM = 0xFF8E66E8.toInt()

        EQUALS_START = 0xFFA578FF.toInt()
        EQUALS_END = 0xFF7C3AED.toInt()
        RESOLVER_START = 0xFF9B6BFF.toInt()
        RESOLVER_END = 0xFF6D28D9.toInt()

        ACCENT_PURPLE = 0xFFB48AFF.toInt()
        ACCENT_PURPLE_SOFT = 0x2AB48AFF
        ACCENT_PURPLE_BORDER = 0x66B48AFF
        SHIFT_GOLD = 0xFFF5C469.toInt()
        SHIFT_BG = 0xFF2C2318.toInt()
        SHIFT_BORDER = 0x88F5C469.toInt()
        SHIFT_FLASH_OVERLAY = 0x4DF5C469
        CMPLX_CYAN = 0xFF7AA2F7.toInt()
        CMPLX_BG = 0xFF15203B.toInt()
        CMPLX_BORDER = 0x777AA2F7

        TEXT_PRIMARY = 0xFFF5F1FF.toInt()
        TEXT_RESULT = 0xFFF5F2FF.toInt()
        TEXT_PREVIEW = 0xFF8D84AD.toInt()
        TEXT_SECONDARY = 0xFFB2A7CC.toInt()
        TEXT_MUTED = 0xFF756A91.toInt()
        MATH_OP = 0xFFCDB4FF.toInt()
        MATH_EQ = 0xFFC5A6FF.toInt()
        MATH_CONST = 0xFFE3A8FF.toInt()
        MATH_VAR = 0xFFB48AFF.toInt()
        ERROR_TEXT = 0xFFFF8DA8.toInt()
        ERROR_SUB = 0xFFD99AA8.toInt()
        ERROR_BG = 0xFF301825.toInt()
        ERROR_BORDER = 0x88FF8DA8.toInt()

        INPUT_BG = 0xFF120E1F.toInt()
        INPUT_BORDER = 0xFF332A54.toInt()
        INPUT_BORDER_FOCUSED = 0xFFB48AFF.toInt()

        SLOT_IDLE_FILL = 0xFF231D3A.toInt()
        SLOT_IDLE_STROKE = 0xFF6B5D94.toInt()
        SLOT_ACTIVE_FILL = 0xFF392666.toInt()
        SLOT_ACTIVE_STROKE = 0xFFB48AFF.toInt()

        KEY_PRESS_OVERLAY = 0x26FFFFFF
        PILL_IDLE_BG = 0xFF211C35.toInt()
        PILL_IDLE_BORDER = 0xFF352D54.toInt()
        TOAST_BG = 0xEE2B1E4A.toInt()
        TOAST_BORDER = 0x99B48AFF.toInt()
    }

    private fun applyAmoled() {
        IS_LIGHT = false

        BG = 0xFF000000.toInt()
        DISPLAY_CARD = 0xFF09070F.toInt()
        DISPLAY_CARD_BOTTOM = 0xFF050409.toInt()
        DISPLAY_RIM = 0xFF241C3D.toInt()
        SHEET_BG = 0xFF0A0812.toInt()
        CARD_ELEVATED = 0xFF120F1D.toInt()
        CARD_BORDER = 0xFF251E3D.toInt()
        BACKDROP = 0xCC000000.toInt()
        DIVIDER = 0xFF1D1730.toInt()

        SCI_KEY = 0xFF0E0B18.toInt()
        SCI_KEY_RIM = 0xFF201A36.toInt()
        NUM_KEY = 0xFF151222.toInt()
        NUM_KEY_RIM = 0xFF282242.toInt()
        OP_KEY = 0xFF221740.toInt()
        OP_KEY_RIM = 0xFF3E2C6E.toInt()
        OP_KEY_TEXT = 0xFFE5D4FF.toInt()
        ACTION_KEY = 0xFF2D1429.toInt()
        ACTION_KEY_RIM = 0xFF4F2447.toInt()
        ACTION_TEXT = 0xFFFFB4C8.toInt()

        X_KEY_BG = 0xFF211740.toInt()
        X_KEY_RIM = 0xFF9A72FF.toInt()
        X_KEY_TEXT = 0xFFECE0FF.toInt()
        EQ_KEY_BG = 0xFF1A1233.toInt()
        EQ_KEY_RIM = 0xFF5D469C.toInt()
        EQ_KEY_TEXT = 0xFFCDB4FF.toInt()

        UTIL_PILL_BG = 0xFF0F0C1A.toInt()
        UTIL_PILL_RIM = 0xFF251E3D.toInt()
        UTIL_PILL_TEXT = 0xFFD2C8EE.toInt()
        UTIL_PILL_ACTIVE_BG = 0xFF241947.toInt()
        UTIL_PILL_ACTIVE_RIM = 0xFF9A72FF.toInt()

        EQUALS_START = 0xFFB084FF.toInt()
        EQUALS_END = 0xFF7C3AED.toInt()
        RESOLVER_START = 0xFFA270FF.toInt()
        RESOLVER_END = 0xFF6D28D9.toInt()

        ACCENT_PURPLE = 0xFFBD96FF.toInt()
        ACCENT_PURPLE_SOFT = 0x2DBD96FF
        ACCENT_PURPLE_BORDER = 0x70BD96FF
        SHIFT_GOLD = 0xFFF7CA72.toInt()
        SHIFT_BG = 0xFF211A0E.toInt()
        SHIFT_BORDER = 0x88F7CA72.toInt()
        SHIFT_FLASH_OVERLAY = 0x4DF7CA72
        CMPLX_CYAN = 0xFF82B1FF.toInt()
        CMPLX_BG = 0xFF0C1429.toInt()
        CMPLX_BORDER = 0x7782B1FF

        TEXT_PRIMARY = 0xFFF8F5FF.toInt()
        TEXT_RESULT = 0xFFFFFFFF.toInt()
        TEXT_PREVIEW = 0xFF8C82AD.toInt()
        TEXT_SECONDARY = 0xFFB8AED4.toInt()
        TEXT_MUTED = 0xFF736891.toInt()
        MATH_OP = 0xFFD2BCFF.toInt()
        MATH_EQ = 0xFFCAAEFF.toInt()
        MATH_CONST = 0xFFE8B0FF.toInt()
        MATH_VAR = 0xFFBD96FF.toInt()
        ERROR_TEXT = 0xFFFF8FA9.toInt()
        ERROR_SUB = 0xFFDF9EAD.toInt()
        ERROR_BG = 0xFF28101C.toInt()
        ERROR_BORDER = 0x88FF8FA9.toInt()

        INPUT_BG = 0xFF08060F.toInt()
        INPUT_BORDER = 0xFF282045.toInt()
        INPUT_BORDER_FOCUSED = 0xFFBD96FF.toInt()

        SLOT_IDLE_FILL = 0xFF171229.toInt()
        SLOT_IDLE_STROKE = 0xFF685A94.toInt()
        SLOT_ACTIVE_FILL = 0xFF32205C.toInt()
        SLOT_ACTIVE_STROKE = 0xFFBD96FF.toInt()

        KEY_PRESS_OVERLAY = 0x26FFFFFF
        PILL_IDLE_BG = 0xFF141024.toInt()
        PILL_IDLE_BORDER = 0xFF2B2347.toInt()
        TOAST_BG = 0xF022163D.toInt()
        TOAST_BORDER = 0xA0BD96FF.toInt()
    }

    private fun applyLight() {
        IS_LIGHT = true

        BG = 0xFFF6F4FC.toInt()
        DISPLAY_CARD = 0xFFFFFFFF.toInt()
        DISPLAY_CARD_BOTTOM = 0xFFF9F7FE.toInt()
        DISPLAY_RIM = 0xFFDDD5F3.toInt()
        SHEET_BG = 0xFFFFFFFF.toInt()
        CARD_ELEVATED = 0xFFF3EFFB.toInt()
        CARD_BORDER = 0xFFDCD3F2.toInt()
        BACKDROP = 0x80120D24.toInt()
        DIVIDER = 0xFFE3DCF5.toInt()

        SCI_KEY = 0xFFECE7F9.toInt()
        SCI_KEY_RIM = 0xFFD5CBEF.toInt()
        NUM_KEY = 0xFFFFFFFF.toInt()
        NUM_KEY_RIM = 0xFFD9D1EE.toInt()
        OP_KEY = 0xFFE5DBFC.toInt()
        OP_KEY_RIM = 0xFFC5B1F5.toInt()
        OP_KEY_TEXT = 0xFF4C1D95.toInt()
        ACTION_KEY = 0xFFFCE7F0.toInt()
        ACTION_KEY_RIM = 0xFFF4B8D2.toInt()
        ACTION_TEXT = 0xFF9D174D.toInt()

        X_KEY_BG = 0xFFDFD1FB.toInt()
        X_KEY_RIM = 0xFF7C3AED.toInt()
        X_KEY_TEXT = 0xFF4C1D95.toInt()
        EQ_KEY_BG = 0xFFE8DFFC.toInt()
        EQ_KEY_RIM = 0xFF8B5CF6.toInt()
        EQ_KEY_TEXT = 0xFF5B21B6.toInt()

        UTIL_PILL_BG = 0xFFFFFFFF.toInt()
        UTIL_PILL_RIM = 0xFFD6CCF0.toInt()
        UTIL_PILL_TEXT = 0xFF3B305E.toInt()
        UTIL_PILL_ACTIVE_BG = 0xFFEDE5FF.toInt()
        UTIL_PILL_ACTIVE_RIM = 0xFF7C3AED.toInt()

        EQUALS_START = 0xFF7C3AED.toInt()
        EQUALS_END = 0xFF5B21B6.toInt()
        RESOLVER_START = 0xFF6D28D9.toInt()
        RESOLVER_END = 0xFF4C1D95.toInt()

        ACCENT_PURPLE = 0xFF6D28D9.toInt()
        ACCENT_PURPLE_SOFT = 0x1D6D28D9
        ACCENT_PURPLE_BORDER = 0x666D28D9
        SHIFT_GOLD = 0xFFB45309.toInt()
        SHIFT_BG = 0xFFFEF3C7.toInt()
        SHIFT_BORDER = 0x88D97706.toInt()
        SHIFT_FLASH_OVERLAY = 0x45D97706
        CMPLX_CYAN = 0xFF0369A1.toInt()
        CMPLX_BG = 0xFFE0F2FE.toInt()
        CMPLX_BORDER = 0x770284C7

        TEXT_PRIMARY = 0xFF19142B.toInt()
        TEXT_RESULT = 0xFF120E21.toInt()
        TEXT_PREVIEW = 0xFF6E648A.toInt()
        TEXT_SECONDARY = 0xFF4E456B.toInt()
        TEXT_MUTED = 0xFF7A7096.toInt()
        MATH_OP = 0xFF6D28D9.toInt()
        MATH_EQ = 0xFF5B21B6.toInt()
        MATH_CONST = 0xFF9333EA.toInt()
        MATH_VAR = 0xFF6D28D9.toInt()
        ERROR_TEXT = 0xFFBE123C.toInt()
        ERROR_SUB = 0xFF881337.toInt()
        ERROR_BG = 0xFFFFE4E6.toInt()
        ERROR_BORDER = 0x88E11D48.toInt()

        INPUT_BG = 0xFFF5F2FC.toInt()
        INPUT_BORDER = 0xFFD4CAEE.toInt()
        INPUT_BORDER_FOCUSED = 0xFF6D28D9.toInt()

        SLOT_IDLE_FILL = 0xFFECE6FA.toInt()
        SLOT_IDLE_STROKE = 0xFF8E7CC2.toInt()
        SLOT_ACTIVE_FILL = 0xFFDDD0FA.toInt()
        SLOT_ACTIVE_STROKE = 0xFF6D28D9.toInt()

        KEY_PRESS_OVERLAY = 0x1A19142B
        PILL_IDLE_BG = 0xFFEDE8F8.toInt()
        PILL_IDLE_BORDER = 0xFFD4CAEE.toInt()
        TOAST_BG = 0xF5FFFFFF.toInt()
        TOAST_BORDER = 0x996D28D9.toInt()
    }

    private fun applyDynamic(context: Context) {
        val nightMode = context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
        val isSystemDark = nightMode == Configuration.UI_MODE_NIGHT_YES

        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            if (isSystemDark) applyDarkPurple() else applyLight()
            return
        }

        val c = { resId: Int -> context.getColor(resId) }

        val n1_0 = c(android.R.color.system_neutral1_0)
        val n1_10 = c(android.R.color.system_neutral1_10)
        val n1_50 = c(android.R.color.system_neutral1_50)
        val n1_100 = c(android.R.color.system_neutral1_100)
        val n1_800 = c(android.R.color.system_neutral1_800)
        val n1_900 = c(android.R.color.system_neutral1_900)
        val n1_1000 = c(android.R.color.system_neutral1_1000)

        val n2_100 = c(android.R.color.system_neutral2_100)
        val n2_200 = c(android.R.color.system_neutral2_200)
        val n2_300 = c(android.R.color.system_neutral2_300)
        val n2_400 = c(android.R.color.system_neutral2_400)
        val n2_500 = c(android.R.color.system_neutral2_500)
        val n2_700 = c(android.R.color.system_neutral2_700)
        val n2_800 = c(android.R.color.system_neutral2_800)

        val a1_100 = c(android.R.color.system_accent1_100)
        val a1_200 = c(android.R.color.system_accent1_200)
        val a1_300 = c(android.R.color.system_accent1_300)
        val a1_500 = c(android.R.color.system_accent1_500)
        val a1_600 = c(android.R.color.system_accent1_600)
        val a1_700 = c(android.R.color.system_accent1_700)
        val a1_800 = c(android.R.color.system_accent1_800)
        val a1_900 = c(android.R.color.system_accent1_900)

        val a2_100 = c(android.R.color.system_accent2_100)
        val a2_400 = c(android.R.color.system_accent2_400)
        val a2_800 = c(android.R.color.system_accent2_800)

        val a3_200 = c(android.R.color.system_accent3_200)
        val a3_600 = c(android.R.color.system_accent3_600)

        if (isSystemDark) {
            IS_LIGHT = false

            BG = blend(n1_1000, n1_900, 0.55f)
            DISPLAY_CARD = n1_900
            DISPLAY_CARD_BOTTOM = blend(n1_1000, n1_900, 0.80f)
            DISPLAY_RIM = blend(n2_800, n2_700, 0.45f)
            SHEET_BG = n1_900
            CARD_ELEVATED = blend(n1_900, n1_800, 0.44f)
            CARD_BORDER = n2_700
            BACKDROP = 0xB8000000.toInt()
            DIVIDER = n2_800

            SCI_KEY = blend(n1_900, n2_800, 0.42f)
            SCI_KEY_RIM = n2_800
            NUM_KEY = blend(n1_900, n1_800, 0.65f)
            NUM_KEY_RIM = blend(n2_800, n2_700, 0.55f)
            OP_KEY = blend(n1_900, a1_800, 0.65f)
            OP_KEY_RIM = blend(a1_700, a1_600, 0.35f)
            OP_KEY_TEXT = a1_100
            ACTION_KEY = 0xFF3B1E30.toInt()
            ACTION_KEY_RIM = 0xFF5A2B45.toInt()
            ACTION_TEXT = 0xFFFFB4C8.toInt()

            X_KEY_BG = blend(a1_900, a1_800, 0.65f)
            X_KEY_RIM = a1_300
            X_KEY_TEXT = a1_100
            EQ_KEY_BG = blend(n1_900, a2_800, 0.72f)
            EQ_KEY_RIM = a2_400
            EQ_KEY_TEXT = a1_200

            UTIL_PILL_BG = blend(n1_900, n2_800, 0.36f)
            UTIL_PILL_RIM = n2_700
            UTIL_PILL_TEXT = n1_100
            UTIL_PILL_ACTIVE_BG = blend(a1_900, a1_800, 0.58f)
            UTIL_PILL_ACTIVE_RIM = a1_300

            EQUALS_START = a1_500
            EQUALS_END = a1_700
            RESOLVER_START = blend(a1_500, a1_600, 0.35f)
            RESOLVER_END = a1_700

            ACCENT_PURPLE = a1_200
            ACCENT_PURPLE_SOFT = withAlpha(a1_200, 0x2A)
            ACCENT_PURPLE_BORDER = withAlpha(a1_200, 0x66)
            SHIFT_GOLD = 0xFFF5C469.toInt()
            SHIFT_BG = 0xFF2C2318.toInt()
            SHIFT_BORDER = 0x88F5C469.toInt()
            SHIFT_FLASH_OVERLAY = 0x4DF5C469
            CMPLX_CYAN = 0xFF7AA2F7.toInt()
            CMPLX_BG = 0xFF15203B.toInt()
            CMPLX_BORDER = 0x777AA2F7

            TEXT_PRIMARY = n1_50
            TEXT_RESULT = n1_10
            TEXT_PREVIEW = n2_300
            TEXT_SECONDARY = n2_200
            TEXT_MUTED = n2_400
            MATH_OP = a1_200
            MATH_EQ = a1_200
            MATH_CONST = a3_200
            MATH_VAR = a1_200
            ERROR_TEXT = 0xFFFF8DA8.toInt()
            ERROR_SUB = 0xFFD99AA8.toInt()
            ERROR_BG = 0xFF301825.toInt()
            ERROR_BORDER = 0x88FF8DA8.toInt()

            INPUT_BG = blend(n1_1000, n1_900, 0.72f)
            INPUT_BORDER = n2_700
            INPUT_BORDER_FOCUSED = a1_200

            SLOT_IDLE_FILL = blend(n1_900, n2_800, 0.55f)
            SLOT_IDLE_STROKE = n2_400
            SLOT_ACTIVE_FILL = blend(a1_900, a1_800, 0.62f)
            SLOT_ACTIVE_STROKE = a1_200

            KEY_PRESS_OVERLAY = 0x26FFFFFF
            PILL_IDLE_BG = blend(n1_900, n2_800, 0.55f)
            PILL_IDLE_BORDER = n2_700
            TOAST_BG = withAlpha(blend(n1_900, a1_800, 0.45f), 0xEE)
            TOAST_BORDER = withAlpha(a1_200, 0x99)
        } else {
            IS_LIGHT = true

            BG = n1_50
            DISPLAY_CARD = n1_0
            DISPLAY_CARD_BOTTOM = n1_10
            DISPLAY_RIM = n2_200
            SHEET_BG = n1_0
            CARD_ELEVATED = n1_50
            CARD_BORDER = n2_200
            BACKDROP = 0x80000000.toInt()
            DIVIDER = n2_100

            SCI_KEY = blend(n1_50, n2_100, 0.65f)
            SCI_KEY_RIM = n2_200
            NUM_KEY = n1_0
            NUM_KEY_RIM = n2_200
            OP_KEY = a1_100
            OP_KEY_RIM = a1_200
            OP_KEY_TEXT = a1_800
            ACTION_KEY = 0xFFFCE7F0.toInt()
            ACTION_KEY_RIM = 0xFFF4B8D2.toInt()
            ACTION_TEXT = 0xFF9D174D.toInt()

            X_KEY_BG = a1_100
            X_KEY_RIM = a1_500
            X_KEY_TEXT = a1_800
            EQ_KEY_BG = a2_100
            EQ_KEY_RIM = a2_400
            EQ_KEY_TEXT = a1_700

            UTIL_PILL_BG = n1_0
            UTIL_PILL_RIM = n2_200
            UTIL_PILL_TEXT = n1_800
            UTIL_PILL_ACTIVE_BG = a1_100
            UTIL_PILL_ACTIVE_RIM = a1_500

            EQUALS_START = a1_500
            EQUALS_END = a1_700
            RESOLVER_START = a1_600
            RESOLVER_END = a1_800

            ACCENT_PURPLE = a1_600
            ACCENT_PURPLE_SOFT = withAlpha(a1_600, 0x1E)
            ACCENT_PURPLE_BORDER = withAlpha(a1_600, 0x66)
            SHIFT_GOLD = 0xFFB45309.toInt()
            SHIFT_BG = 0xFFFEF3C7.toInt()
            SHIFT_BORDER = 0x88D97706.toInt()
            SHIFT_FLASH_OVERLAY = 0x45D97706
            CMPLX_CYAN = 0xFF0369A1.toInt()
            CMPLX_BG = 0xFFE0F2FE.toInt()
            CMPLX_BORDER = 0x770284C7

            TEXT_PRIMARY = n1_900
            TEXT_RESULT = n1_1000
            TEXT_PREVIEW = n2_500
            TEXT_SECONDARY = n2_700
            TEXT_MUTED = n2_500
            MATH_OP = a1_600
            MATH_EQ = a1_700
            MATH_CONST = a3_600
            MATH_VAR = a1_600
            ERROR_TEXT = 0xFFBE123C.toInt()
            ERROR_SUB = 0xFF881337.toInt()
            ERROR_BG = 0xFFFFE4E6.toInt()
            ERROR_BORDER = 0x88E11D48.toInt()

            INPUT_BG = n1_50
            INPUT_BORDER = n2_200
            INPUT_BORDER_FOCUSED = a1_600

            SLOT_IDLE_FILL = n2_100
            SLOT_IDLE_STROKE = n2_400
            SLOT_ACTIVE_FILL = a1_100
            SLOT_ACTIVE_STROKE = a1_600

            KEY_PRESS_OVERLAY = 0x1A000000
            PILL_IDLE_BG = n2_100
            PILL_IDLE_BORDER = n2_200
            TOAST_BG = withAlpha(n1_0, 0xF4)
            TOAST_BORDER = withAlpha(a1_600, 0x99)
        }
    }

    fun dp(context: Context, value: Float): Float =
        TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            value,
            context.resources.displayMetrics
        )

    fun dpInt(context: Context, value: Float): Int = dp(context, value).toInt()

    fun sp(context: Context, value: Float): Float =
        TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_SP,
            value,
            context.resources.displayMetrics
        )

    fun roundedDrawable(
        fillColor: Int,
        radiusPx: Float,
        strokeWidthPx: Int = 0,
        strokeColor: Int = Color.TRANSPARENT
    ): GradientDrawable = GradientDrawable().apply {
        shape = GradientDrawable.RECTANGLE
        cornerRadius = radiusPx
        setColor(fillColor)
        if (strokeWidthPx > 0) {
            setStroke(strokeWidthPx, strokeColor)
        }
    }

    fun gradientRoundedDrawable(
        startColor: Int,
        endColor: Int,
        radiusPx: Float
    ): GradientDrawable = GradientDrawable(
        GradientDrawable.Orientation.TL_BR,
        intArrayOf(startColor, endColor)
    ).apply {
        shape = GradientDrawable.RECTANGLE
        cornerRadius = radiusPx
    }

    fun topRoundedDrawable(
        fillColor: Int,
        radiusPx: Float,
        strokeWidthPx: Int = 0,
        strokeColor: Int = Color.TRANSPARENT
    ): GradientDrawable = GradientDrawable().apply {
        shape = GradientDrawable.RECTANGLE
        cornerRadii = floatArrayOf(
            radiusPx, radiusPx,
            radiusPx, radiusPx,
            0f, 0f,
            0f, 0f
        )
        setColor(fillColor)
        if (strokeWidthPx > 0) {
            setStroke(strokeWidthPx, strokeColor)
        }
    }
}

/**
 * Loads bundled Plus Jakarta Sans & JetBrains Mono static TTF fonts once per process,
 * falling back cleanly to system fonts if an asset is absent.
 */
object AppFonts {
    var sansRegular: Typeface = Typeface.SANS_SERIF
        private set
    var sansMedium: Typeface = Typeface.SANS_SERIF
        private set
    var sansSemiBold: Typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
        private set
    var sansBold: Typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
        private set

    var monoRegular: Typeface = Typeface.MONOSPACE
        private set
    var monoMedium: Typeface = Typeface.MONOSPACE
        private set
    var monoBold: Typeface = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD)
        private set
    var monoItalic: Typeface = Typeface.create(Typeface.MONOSPACE, Typeface.ITALIC)
        private set

    private var initialized = false

    fun init(assets: AssetManager) {
        if (initialized) return
        initialized = true
        sansRegular = loadOrDefault(assets, "fonts/PlusJakartaSans-Regular.ttf", Typeface.SANS_SERIF)
        sansMedium = loadOrDefault(assets, "fonts/PlusJakartaSans-Medium.ttf", sansRegular)
        sansSemiBold = loadOrDefault(
            assets,
            "fonts/PlusJakartaSans-SemiBold.ttf",
            Typeface.create(sansRegular, Typeface.BOLD)
        )
        sansBold = loadOrDefault(
            assets,
            "fonts/PlusJakartaSans-Bold.ttf",
            Typeface.create(sansRegular, Typeface.BOLD)
        )

        monoRegular = loadOrDefault(assets, "fonts/JetBrainsMono-Regular.ttf", Typeface.MONOSPACE)
        monoMedium = loadOrDefault(assets, "fonts/JetBrainsMono-Medium.ttf", monoRegular)
        monoBold = loadOrDefault(
            assets,
            "fonts/JetBrainsMono-Bold.ttf",
            Typeface.create(monoRegular, Typeface.BOLD)
        )
        monoItalic = loadOrDefault(
            assets,
            "fonts/JetBrainsMono-Italic.ttf",
            Typeface.create(monoRegular, Typeface.ITALIC)
        )
    }

    private fun loadOrDefault(assets: AssetManager, path: String, fallback: Typeface): Typeface {
        return try {
            Typeface.createFromAsset(assets, path)
        } catch (_: Exception) {
            fallback
        }
    }
}

/**
 * Lightweight anti-aliased vector icon button drawn directly on Canvas.
 */
class VectorIconButton(
    context: Context,
    private val iconKind: IconKind,
    var iconTint: Int = Theme.TEXT_SECONDARY
) : View(context) {

    enum class IconKind { HISTORY, SETTINGS, COPY, PASTE, CLOSE }

    private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
        color = Theme.PILL_IDLE_BG
    }
    private val pressPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
        color = Theme.KEY_PRESS_OVERLAY
    }
    private val rectF = RectF()
    private val path = Path()

    var drawPillBackground: Boolean = true
        set(value) {
            field = value
            invalidate()
        }

    init {
        isClickable = true
        isFocusable = true
        contentDescription = when (iconKind) {
            IconKind.HISTORY -> "Historial"
            IconKind.SETTINGS -> "Ajustes"
            IconKind.COPY -> "Copiar"
            IconKind.PASTE -> "Pegar"
            IconKind.CLOSE -> "Cerrar"
        }
    }

    fun applyTheme(tint: Int = Theme.TEXT_SECONDARY) {
        iconTint = tint
        bgPaint.color = Theme.PILL_IDLE_BG
        pressPaint.color = Theme.KEY_PRESS_OVERLAY
        invalidate()
    }

    override fun drawableStateChanged() {
        super.drawableStateChanged()
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return

        val corner = Theme.dp(context, 10f)
        if (drawPillBackground) {
            rectF.set(0f, 0f, w, h)
            canvas.drawRoundRect(rectF, corner, corner, bgPaint)
            if (isPressed) {
                canvas.drawRoundRect(rectF, corner, corner, pressPaint)
            }
        } else if (isPressed) {
            rectF.set(0f, 0f, w, h)
            canvas.drawRoundRect(rectF, corner, corner, pressPaint)
        }

        val cx = w * 0.5f
        val cy = h * 0.5f
        val iconSize = minOf(w, h) * 0.48f
        val r = iconSize * 0.5f
        strokePaint.color = iconTint
        strokePaint.strokeWidth = Theme.dp(context, 1.7f)

        when (iconKind) {
            IconKind.HISTORY -> {
                rectF.set(cx - r, cy - r, cx + r, cy + r)
                canvas.drawArc(rectF, -145f, 305f, false, strokePaint)
                val ax = cx - r * 0.86f
                val ay = cy - r * 0.52f
                path.reset()
                path.moveTo(ax - r * 0.08f, ay - r * 0.42f)
                path.lineTo(ax - r * 0.08f, ay + r * 0.14f)
                path.lineTo(ax + r * 0.48f, ay + r * 0.14f)
                canvas.drawPath(path, strokePaint)
                canvas.drawLine(cx, cy - r * 0.45f, cx, cy + r * 0.04f, strokePaint)
                canvas.drawLine(cx, cy + r * 0.04f, cx + r * 0.34f, cy + r * 0.24f, strokePaint)
            }

            IconKind.SETTINGS -> {
                canvas.drawCircle(cx, cy, r * 0.36f, strokePaint)
                val inner = r * 0.68f
                val outer = r * 1.02f
                for (i in 0 until 8) {
                    val angle = i * Math.PI / 4.0
                    val cosA = kotlin.math.cos(angle).toFloat()
                    val sinA = kotlin.math.sin(angle).toFloat()
                    canvas.drawLine(
                        cx + cosA * inner,
                        cy + sinA * inner,
                        cx + cosA * outer,
                        cy + sinA * outer,
                        strokePaint
                    )
                }
                canvas.drawCircle(cx, cy, r * 0.72f, strokePaint)
            }

            IconKind.COPY -> {
                val cr = Theme.dp(context, 2f)
                rectF.set(cx - r * 0.25f, cy - r * 0.25f, cx + r * 0.9f, cy + r * 0.9f)
                canvas.drawRoundRect(rectF, cr, cr, strokePaint)
                path.reset()
                path.moveTo(cx - r * 0.42f, cy + r * 0.45f)
                path.lineTo(cx - r * 0.82f, cy + r * 0.45f)
                path.lineTo(cx - r * 0.82f, cy - r * 0.82f)
                path.lineTo(cx + r * 0.45f, cy - r * 0.82f)
                path.lineTo(cx + r * 0.45f, cy - r * 0.42f)
                canvas.drawPath(path, strokePaint)
            }

            IconKind.PASTE -> {
                val cr = Theme.dp(context, 1.8f)
                rectF.set(cx - r * 0.72f, cy - r * 0.62f, cx + r * 0.72f, cy + r * 0.90f)
                canvas.drawRoundRect(rectF, cr, cr, strokePaint)
                val clipCr = Theme.dp(context, 1.2f)
                rectF.set(cx - r * 0.34f, cy - r * 0.90f, cx + r * 0.34f, cy - r * 0.44f)
                canvas.drawRoundRect(rectF, clipCr, clipCr, strokePaint)
                canvas.drawLine(cx - r * 0.36f, cy + r * 0.06f, cx + r * 0.36f, cy + r * 0.06f, strokePaint)
                canvas.drawLine(cx - r * 0.36f, cy + r * 0.42f, cx + r * 0.22f, cy + r * 0.42f, strokePaint)
            }

            IconKind.CLOSE -> {
                val d = r * 0.65f
                canvas.drawLine(cx - d, cy - d, cx + d, cy + d, strokePaint)
                canvas.drawLine(cx + d, cy - d, cx - d, cy + d, strokePaint)
            }
        }
    }
}
