package com.calcular.app

import android.content.Context
import android.content.res.AssetManager
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.util.TypedValue
import android.view.View

/**
 * Material You Dark + Purple palette, typography, and lightweight drawing helpers.
 * Pure Android SDK — zero AndroidX or Compose dependencies.
 */
object Theme {
    // Core Surfaces
    const val BG = 0xFF0C0A13.toInt()
    const val DISPLAY_CARD = 0xFF151223.toInt()
    const val DISPLAY_CARD_BOTTOM = 0xFF120F1E.toInt()
    const val DISPLAY_RIM = 0xFF2D254A.toInt()
    const val SHEET_BG = 0xFF151223.toInt()
    const val CARD_ELEVATED = 0xFF1E1932.toInt()
    const val CARD_BORDER = 0xFF2E264B.toInt()
    const val BACKDROP = 0xB806040C.toInt()

    // Key Surfaces (Touch-First v3.0)
    const val SCI_KEY = 0xFF1C182C.toInt()
    const val SCI_KEY_RIM = 0xFF2B2445.toInt()
    const val NUM_KEY = 0xFF27223C.toInt()
    const val NUM_KEY_RIM = 0xFF383157.toInt()
    const val OP_KEY = 0xFF302354.toInt()
    const val OP_KEY_RIM = 0xFF473578.toInt()
    const val ACTION_KEY = 0xFF3B1E36.toInt()
    const val ACTION_KEY_RIM = 0xFF562B4E.toInt()
    const val ACTION_TEXT = 0xFFFFB4C8.toInt()

    // Dedicated Equation & Unknown Keys
    const val X_KEY_BG = 0xFF2D2152.toInt()
    const val X_KEY_RIM = 0xFF8C66E6.toInt()
    const val X_KEY_TEXT = 0xFFE6D6FF.toInt()
    const val EQ_KEY_BG = 0xFF241B40.toInt()
    const val EQ_KEY_RIM = 0xFF5D469C.toInt()
    const val EQ_KEY_TEXT = 0xFFC5A6FF.toInt()

    // Utility Strip Pills
    const val UTIL_PILL_BG = 0xFF1A152B.toInt()
    const val UTIL_PILL_RIM = 0xFF2F264D.toInt()
    const val UTIL_PILL_TEXT = 0xFFCBC1E6.toInt()
    const val UTIL_PILL_ACTIVE_BG = 0xFF2C2050.toInt()
    const val UTIL_PILL_ACTIVE_RIM = 0xFF8E66E8.toInt()

    // Hero Equals / Resolver Gradient
    const val EQUALS_START = 0xFFA578FF.toInt()
    const val EQUALS_END = 0xFF7C3AED.toInt()
    const val RESOLVER_START = 0xFF9B6BFF.toInt()
    const val RESOLVER_END = 0xFF6D28D9.toInt()

    // Accents & Modes
    const val ACCENT_PURPLE = 0xFFB48AFF.toInt()
    const val ACCENT_PURPLE_SOFT = 0x2AB48AFF
    const val ACCENT_PURPLE_BORDER = 0x66B48AFF
    const val SHIFT_GOLD = 0xFFF5C469.toInt()
    const val SHIFT_BG = 0xFF2C2318.toInt()
    const val SHIFT_BORDER = 0x88F5C469.toInt()
    const val SHIFT_FLASH_OVERLAY = 0x4DF5C469
    const val CMPLX_CYAN = 0xFF7EE3FF.toInt()
    const val CMPLX_BG = 0xFF162834.toInt()
    const val CMPLX_BORDER = 0x777EE3FF

    // Text & Math
    const val TEXT_PRIMARY = 0xFFF5F1FF.toInt()
    const val TEXT_RESULT = 0xFFF5F2FF.toInt()
    const val TEXT_PREVIEW = 0xFF8D84AD.toInt()
    const val TEXT_SECONDARY = 0xFFB2A7CC.toInt()
    const val TEXT_MUTED = 0xFF756A91.toInt()
    const val MATH_OP = 0xFFCDB4FF.toInt()
    const val MATH_EQ = 0xFFC5A6FF.toInt()
    const val MATH_CONST = 0xFFE3A8FF.toInt()
    const val MATH_VAR = 0xFFB48AFF.toInt()
    const val ERROR_TEXT = 0xFFFF8DA8.toInt()
    const val ERROR_SUB = 0xFFD99AA8.toInt()
    const val ERROR_BG = 0xFF301825.toInt()
    const val ERROR_BORDER = 0x88FF8DA8.toInt()

    // Input Fields (Systems & Search)
    const val INPUT_BG = 0xFF120E1F.toInt()
    const val INPUT_BORDER = 0xFF332A54.toInt()
    const val INPUT_BORDER_FOCUSED = 0xFFB48AFF.toInt()

    // Empty Slots & Caret
    const val SLOT_IDLE_FILL = 0xFF231D3A.toInt()
    const val SLOT_IDLE_STROKE = 0xFF6B5D94.toInt()
    const val SLOT_ACTIVE_FILL = 0xFF392666.toInt()
    const val SLOT_ACTIVE_STROKE = 0xFFB48AFF.toInt()

    // Press & Pill Surfaces
    const val KEY_PRESS_OVERLAY = 0x26FFFFFF
    const val PILL_IDLE_BG = 0xFF211C35.toInt()
    const val PILL_IDLE_BORDER = 0xFF352D54.toInt()
    const val TOAST_BG = 0xEE2B1E4A.toInt()
    const val TOAST_BORDER = 0x99B48AFF.toInt()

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
    private val badgeBgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
        color = Theme.EQUALS_END
    }
    private val badgeTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.WHITE
        textAlign = Paint.Align.CENTER
        typeface = AppFonts.sansBold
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

    var badgeCount: Int = 0
        set(value) {
            if (field != value) {
                field = value
                invalidate()
            }
        }

    var drawPillBackground: Boolean = true
        set(value) {
            field = value
            invalidate()
        }

    init {
        isClickable = true
        isFocusable = true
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

        if (iconKind == IconKind.HISTORY && badgeCount > 0) {
            val label = if (badgeCount > 99) "99" else badgeCount.toString()
            badgeTextPaint.textSize = Theme.sp(context, 8.5f)
            val badgeH = Theme.dp(context, 14f)
            val badgeW = maxOf(badgeH, badgeTextPaint.measureText(label) + Theme.dp(context, 6f))
            val right = w - Theme.dp(context, 1.5f)
            val top = Theme.dp(context, 1.5f)
            rectF.set(right - badgeW, top, right, top + badgeH)
            canvas.drawRoundRect(rectF, badgeH * 0.5f, badgeH * 0.5f, badgeBgPaint)
            val fm = badgeTextPaint.fontMetrics
            val textY = rectF.centerY() - (fm.ascent + fm.descent) * 0.5f
            canvas.drawText(label, rectF.centerX(), textY, badgeTextPaint)
        }
    }
}
