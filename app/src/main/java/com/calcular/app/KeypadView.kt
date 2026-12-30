package com.calcular.app

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.animation.DecelerateInterpolator
import android.widget.FrameLayout
import android.widget.LinearLayout
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/**
 * CalculaR v3.2 Touch-First, Ultra-Clean Scientific Keypad:
 * - Slim Touch Utility Strip (normal: Sistemas | Variables | Constantes | f(x) | ENG)
 *   switching seamlessly to System Utility Strip (x | y | z | w | + Ec.)
 * - Spacious 3×5 Scientific Pad (Σ□/Π□, dedicated pure `x` key, dedicated `=` eq. key)
 * - Extra-Tall 4×5 Numeric & Operator Pad with dynamic `=` / `Resolver` hero button
 * - Direct swipe-up gesture AND long-press (~380ms) on every secondary key (no SHIFT clutter)
 */
class KeypadView(context: Context) : LinearLayout(context) {

    var onKeyPress: ((String) -> Unit)? = null
    var onOpenSystems: (() -> Unit)? = null
    var onAddSystemEq: (() -> Unit)? = null
    var onOpenVariables: (() -> Unit)? = null
    var onOpenConstants: (() -> Unit)? = null
    var onToggleFunc: (() -> Unit)? = null
    var onToggleEng: ((dir: Int) -> Unit)? = null
    var onToggleStoMode: (() -> Unit)? = null
    var onStoreToVar: ((String) -> Unit)? = null
    var onSecondaryGestureTriggered: ((String) -> Unit)? = null

    var isStoMode: Boolean = false
        private set

    private val allKeys = ArrayList<CalcKeyView>(36)
    private val allPills = ArrayList<UtilityPillView>(12)
    private val keyMap = HashMap<String, CalcKeyView>(36)
    private val stoTargets = HashMap<String, String>(8)
    private val scratchLoc = IntArray(2)
    private lateinit var commaKey: CalcKeyView
    private lateinit var equalsKey: CalcKeyView

    private lateinit var normalStrip: LinearLayout
    private lateinit var systemStrip: LinearLayout
    private lateinit var systemsPill: UtilityPillView
    private lateinit var variablesPill: UtilityPillView
    private lateinit var addEqPill: UtilityPillView
    private lateinit var funcPill: UtilityPillView
    private lateinit var engPill: UtilityPillView

    private var currentIndicators = Indicators()

    private val density = context.resources.displayMetrics.density
    private val paintPool = KeypadPaintPool(density)
    private fun dpInt(v: Float): Int = (v * density).toInt()

    init {
        stoTargets["key_7"] = "A"
        stoTargets["key_8"] = "B"
        stoTargets["key_9"] = "C"
        stoTargets["key_4"] = "D"
        stoTargets["key_5"] = "E"
        stoTargets["key_6"] = "F"
        stoTargets["key_1"] = "y"
        stoTargets["key_uservar_X"] = "x"

        orientation = VERTICAL
        clipChildren = false
        clipToPadding = false
        val padH = dpInt(10f)
        val padTop = dpInt(4f)
        val padBot = dpInt(6f)
        setPadding(padH, padTop, padH, padBot)

        buildUtilityStrip()
        addSpacer(dpInt(7f))
        buildScientificPad()
        addSpacer(dpInt(8f))
        buildNumericPad()
    }

    fun getKeyView(code: String): View? = keyMap[code]

    fun getSystemsPillView(): View = systemsPill

    fun getFuncPillView(): View = funcPill

    fun getVariablesPillView(): View = variablesPill

    fun getStoTargetViews(): List<View> = stoTargets.keys.mapNotNull { keyMap[it] }

    fun setStoMode(active: Boolean) {
        if (isStoMode == active) return
        isStoMode = active
        variablesPill.isToggledActive = active
        for (k in allKeys) {
            k.stoModeActive = active
        }
    }

    fun isPointOnStoTarget(rawX: Float, rawY: Float): Boolean {
        if (!isStoMode || !isShown) return false
        for (code in stoTargets.keys) {
            val v = keyMap[code] ?: continue
            if (!v.isShown) continue
            v.getLocationOnScreen(scratchLoc)
            val l = scratchLoc[0].toFloat()
            val t = scratchLoc[1].toFloat()
            if (rawX >= l && rawX <= l + v.width && rawY >= t && rawY <= t + v.height) {
                return true
            }
        }
        return false
    }

    fun applyTheme() {
        paintPool.applyTheme()
        for (p in allPills) {
            p.applyTheme()
        }
        for (k in allKeys) {
            k.applyTheme()
        }
        invalidate()
    }

    fun updateState(state: EngineState) {
        val ind = state.indicators
        currentIndicators = ind
        commaKey.dynamicPrimaryOverride = ind.decimalSeparator
        equalsKey.isEquationMode = state.isEquationMode

        val inSys = state.system.active
        if (inSys && isStoMode) {
            setStoMode(false)
        }
        normalStrip.visibility = if (inSys) GONE else VISIBLE
        systemStrip.visibility = if (inSys) VISIBLE else GONE
        if (inSys) {
            val canAdd = state.system.canAddEquation
            addEqPill.isEnabled = canAdd
            addEqPill.alpha = if (canAdd) 1f else 0.42f
        }

        variablesPill.isShiftMorphed = ind.shift
        engPill.isShiftMorphed = ind.shift

        for (k in allKeys) {
            k.updateIndicators(ind)
        }
    }

    fun setFuncOpen(open: Boolean) {
        funcPill.isToggledActive = open
    }

    private fun addSpacer(heightPx: Int) {
        addView(View(context), LayoutParams(LayoutParams.MATCH_PARENT, heightPx))
    }

    private fun registerPill(pill: UtilityPillView): UtilityPillView {
        allPills.add(pill)
        return pill
    }

    private fun buildUtilityStrip() {
        val host = FrameLayout(context).apply {
            clipChildren = false
            clipToPadding = false
        }

        // 1. Normal Utility Strip: Sistemas | Variables | Constantes | f(x) | ENG
        normalStrip = LinearLayout(context).apply {
            orientation = HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            clipChildren = false
            clipToPadding = false
        }
        val gap = dpInt(5f)

        systemsPill = registerPill(
            UtilityPillView(
                context = context,
                paintPool = paintPool,
                primaryLabel = "Sistemas",
                onTap = { onOpenSystems?.invoke() }
            )
        )
        variablesPill = registerPill(
            UtilityPillView(
                context = context,
                paintPool = paintPool,
                primaryLabel = "Variables",
                shiftLabel = "STO",
                onTap = {
                    if (currentIndicators.shift) {
                        onToggleStoMode?.invoke()
                    } else {
                        onOpenVariables?.invoke()
                    }
                },
                onLongPress = { onToggleStoMode?.invoke() }
            )
        )
        val constantsPill = registerPill(
            UtilityPillView(
                context = context,
                paintPool = paintPool,
                primaryLabel = "Constantes",
                onTap = { onOpenConstants?.invoke() }
            )
        )
        funcPill = registerPill(
            UtilityPillView(
                context = context,
                paintPool = paintPool,
                primaryLabel = "f(x)",
                onTap = { onToggleFunc?.invoke() }
            )
        )
        engPill = registerPill(
            UtilityPillView(
                context = context,
                paintPool = paintPool,
                primaryLabel = "ENG",
                shiftLabel = "←",
                onTap = {
                    val dir = if (currentIndicators.shift) -1 else 1
                    onToggleEng?.invoke(dir)
                },
                onLongPress = {
                    onToggleEng?.invoke(-1)
                }
            )
        )

        normalStrip.addView(systemsPill, LayoutParams(0, LayoutParams.MATCH_PARENT, 1.18f).apply { rightMargin = gap })
        normalStrip.addView(variablesPill, LayoutParams(0, LayoutParams.MATCH_PARENT, 1.18f).apply { rightMargin = gap })
        normalStrip.addView(constantsPill, LayoutParams(0, LayoutParams.MATCH_PARENT, 1.32f).apply { rightMargin = gap })
        normalStrip.addView(funcPill, LayoutParams(0, LayoutParams.MATCH_PARENT, 0.80f).apply { rightMargin = gap })
        normalStrip.addView(engPill, LayoutParams(0, LayoutParams.MATCH_PARENT, 0.88f))

        // 2. System Mode Utility Strip (spacious 5 pills — Salir lives in SystemsModeView header)
        systemStrip = LinearLayout(context).apply {
            orientation = HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            clipChildren = false
            clipToPadding = false
            visibility = GONE
        }
        val xPill = registerPill(
            UtilityPillView(
                context = context,
                paintPool = paintPool,
                primaryLabel = "x",
                isPurpleVarAccent = true,
                onTap = { onKeyPress?.invoke("key_uservar_X") }
            )
        )
        val yPill = registerPill(
            UtilityPillView(
                context = context,
                paintPool = paintPool,
                primaryLabel = "y",
                isPurpleVarAccent = true,
                onTap = { onKeyPress?.invoke("key_uservar_Y") }
            )
        )
        val zPill = registerPill(
            UtilityPillView(
                context = context,
                paintPool = paintPool,
                primaryLabel = "z",
                isPurpleVarAccent = true,
                onTap = { onKeyPress?.invoke("key_uservar_Z") }
            )
        )
        val wPill = registerPill(
            UtilityPillView(
                context = context,
                paintPool = paintPool,
                primaryLabel = "w",
                isPurpleVarAccent = true,
                onTap = { onKeyPress?.invoke("key_uservar_W") }
            )
        )
        addEqPill = registerPill(
            UtilityPillView(
                context = context,
                paintPool = paintPool,
                primaryLabel = "+ Ec.",
                isPurpleVarAccent = true,
                onTap = { onAddSystemEq?.invoke() }
            )
        )

        systemStrip.addView(xPill, LayoutParams(0, LayoutParams.MATCH_PARENT, 1.0f).apply { rightMargin = gap })
        systemStrip.addView(yPill, LayoutParams(0, LayoutParams.MATCH_PARENT, 1.0f).apply { rightMargin = gap })
        systemStrip.addView(zPill, LayoutParams(0, LayoutParams.MATCH_PARENT, 1.0f).apply { rightMargin = gap })
        systemStrip.addView(wPill, LayoutParams(0, LayoutParams.MATCH_PARENT, 1.0f).apply { rightMargin = gap })
        systemStrip.addView(addEqPill, LayoutParams(0, LayoutParams.MATCH_PARENT, 1.25f))

        host.addView(normalStrip, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT))
        host.addView(systemStrip, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT))

        addView(host, LayoutParams(LayoutParams.MATCH_PARENT, 0, 0.68f))
    }

    private fun buildScientificPad() {
        val rows = listOf(
            listOf(
                KeySpec(
                    code = "key_sum",
                    style = KeyStyle.SCI,
                    primaryLabel = "Σ□",
                    primaryGlyph = CustomGlyph.SUM_BOX,
                    shiftCode = "key_prod",
                    shiftLabel = "Π□",
                    shiftGlyph = CustomGlyph.PROD_BOX,
                    cmplxOverride = KeySpec(
                        code = "key_i",
                        style = KeyStyle.CMPLX,
                        primaryLabel = "i",
                        shiftCode = "key_polar_angle",
                        shiftLabel = "∠"
                    )
                ),
                KeySpec(
                    code = "key_integ",
                    style = KeyStyle.SCI,
                    primaryLabel = "∫□",
                    primaryGlyph = CustomGlyph.INTEGRAL_BOX,
                    shiftCode = "key_deriv",
                    shiftLabel = "d/dx",
                    cmplxOverride = KeySpec(
                        code = "key_arg",
                        style = KeyStyle.CMPLX,
                        primaryLabel = "arg",
                        shiftCode = "key_conj",
                        shiftLabel = "conj"
                    )
                ),
                KeySpec(
                    code = "key_abs",
                    style = KeyStyle.SCI,
                    primaryLabel = "|□|",
                    shiftCode = "key_mod",
                    shiftLabel = "mod",
                    cmplxOverride = KeySpec(
                        code = "key_re",
                        style = KeyStyle.CMPLX,
                        primaryLabel = "Re",
                        shiftCode = "key_im",
                        shiftLabel = "Im"
                    )
                ),
                KeySpec(
                    code = "key_sqrt",
                    style = KeyStyle.SCI,
                    primaryLabel = "√□",
                    primaryGlyph = CustomGlyph.SQRT_BOX,
                    shiftCode = "key_sqrt3",
                    shiftLabel = "³√□",
                    shiftGlyph = CustomGlyph.CBRT_BOX
                ),
                KeySpec(
                    code = "key_pow2",
                    style = KeyStyle.SCI,
                    primaryLabel = "x²",
                    shiftCode = "key_pow3",
                    shiftLabel = "x³"
                )
            ),
            listOf(
                KeySpec("key_uservar_X", KeyStyle.VAR_X, "x"),
                KeySpec(
                    code = "key_pown",
                    style = KeyStyle.SCI,
                    primaryLabel = "x^□",
                    primaryGlyph = CustomGlyph.POW_BOX,
                    shiftCode = "key_sqrtn",
                    shiftLabel = "ⁿ√□",
                    shiftGlyph = CustomGlyph.NTHROOT_BOX
                ),
                KeySpec(
                    code = "key_pow_minus1",
                    style = KeyStyle.SCI,
                    primaryLabel = "x⁻¹",
                    shiftCode = "key_faculty",
                    shiftLabel = "x!"
                ),
                KeySpec(
                    code = "key_ln",
                    style = KeyStyle.SCI,
                    primaryLabel = "ln",
                    shiftCode = "key_epow",
                    shiftLabel = "e^□",
                    shiftGlyph = CustomGlyph.EXP_BOX
                ),
                KeySpec(
                    code = "key_log",
                    style = KeyStyle.SCI,
                    primaryLabel = "log",
                    shiftCode = "key_logn",
                    shiftLabel = "log□",
                    shiftGlyph = CustomGlyph.LOG_BASE_BOX
                )
            ),
            listOf(
                KeySpec(
                    code = "key_sin",
                    style = KeyStyle.SCI,
                    primaryLabel = "sin",
                    shiftCode = "key_sin_minus1",
                    shiftLabel = "sin⁻¹"
                ),
                KeySpec(
                    code = "key_cos",
                    style = KeyStyle.SCI,
                    primaryLabel = "cos",
                    shiftCode = "key_cos_minus1",
                    shiftLabel = "cos⁻¹"
                ),
                KeySpec(
                    code = "key_tan",
                    style = KeyStyle.SCI,
                    primaryLabel = "tan",
                    shiftCode = "key_tan_minus1",
                    shiftLabel = "tan⁻¹"
                ),
                KeySpec(
                    code = "key_lparen",
                    style = KeyStyle.SCI,
                    primaryLabel = "(",
                    shiftCode = "key_perc",
                    shiftLabel = "%",
                    cmplxOverride = KeySpec(
                        code = "key_lparen",
                        style = KeyStyle.SCI,
                        primaryLabel = "(",
                        shiftCode = "key_abs",
                        shiftLabel = "|□|",
                        isCmplxShiftHint = true
                    )
                ),
                KeySpec(
                    code = "key_rparen",
                    style = KeyStyle.SCI,
                    primaryLabel = ")",
                    shiftCode = "key_deg",
                    shiftLabel = "° ′ ″"
                )
            )
        )

        val container = LinearLayout(context).apply {
            orientation = VERTICAL
            clipChildren = false
            clipToPadding = false
        }
        val gap = dpInt(6f)
        for (r in rows.indices) {
            val rowLayout = LinearLayout(context).apply {
                orientation = HORIZONTAL
                clipChildren = false
            }
            val row = rows[r]
            for (c in row.indices) {
                rowLayout.addView(
                    makeKey(row[c]),
                    weightedKeyParams(marginEnd = if (c < row.lastIndex) gap else 0)
                )
            }
            val lp = LayoutParams(LayoutParams.MATCH_PARENT, 0, 1f).apply {
                if (r < rows.lastIndex) bottomMargin = gap
            }
            container.addView(rowLayout, lp)
        }
        addView(container, LayoutParams(LayoutParams.MATCH_PARENT, 0, 3.60f))
    }

    private fun buildNumericPad() {
        val rows = listOf(
            listOf(
                KeySpec("key_7", KeyStyle.NUM, "7", shiftCode = "key_uservar_A", shiftLabel = "A"),
                KeySpec("key_8", KeyStyle.NUM, "8", shiftCode = "key_uservar_B", shiftLabel = "B"),
                KeySpec("key_9", KeyStyle.NUM, "9", shiftCode = "key_uservar_C", shiftLabel = "C"),
                KeySpec("key_del", KeyStyle.ACTION, "DEL", repeatable = true),
                KeySpec("key_ac", KeyStyle.ACTION, "AC", shiftCode = "key_undo", shiftLabel = "↶")
            ),
            listOf(
                KeySpec("key_4", KeyStyle.NUM, "4", shiftCode = "key_uservar_D", shiftLabel = "D"),
                KeySpec("key_5", KeyStyle.NUM, "5", shiftCode = "key_uservar_E", shiftLabel = "E"),
                KeySpec("key_6", KeyStyle.NUM, "6", shiftCode = "key_uservar_F", shiftLabel = "F"),
                KeySpec("key_x", KeyStyle.OP, "×"),
                KeySpec(
                    code = "key_frac",
                    style = KeyStyle.OP,
                    primaryLabel = "□/□",
                    primaryGlyph = CustomGlyph.FRAC_BOX,
                    shiftCode = "key_div",
                    shiftLabel = "÷"
                )
            ),
            listOf(
                KeySpec("key_1", KeyStyle.NUM, "1", shiftCode = "key_uservar_Y", shiftLabel = "y"),
                KeySpec("key_2", KeyStyle.NUM, "2"),
                KeySpec("key_3", KeyStyle.NUM, "3"),
                KeySpec("key_plus", KeyStyle.OP, "+", shiftCode = "key_M_plus", shiftLabel = "M+"),
                KeySpec("key_minus", KeyStyle.OP, "−", shiftCode = "key_M_minus", shiftLabel = "M−")
            ),
            listOf(
                KeySpec("key_0", KeyStyle.NUM, "0"),
                KeySpec("key_comma", KeyStyle.NUM, "."),
                KeySpec(
                    code = "key_pow10",
                    style = KeyStyle.NUM_SCI,
                    primaryLabel = "×10ˣ",
                    primaryGlyph = CustomGlyph.POW10_X,
                    shiftCode = "key_pi",
                    shiftLabel = "π"
                ),
                KeySpec(
                    code = "key_Ans",
                    style = KeyStyle.NUM_ANS,
                    primaryLabel = "Ans",
                    shiftCode = "key_e",
                    shiftLabel = "e"
                ),
                KeySpec(
                    code = "key_equals",
                    style = KeyStyle.EQUALS,
                    primaryLabel = "=",
                    shiftCode = "key_eq_sign",
                    shiftLabel = "= ec."
                )
            )
        )

        val container = LinearLayout(context).apply {
            orientation = VERTICAL
            clipChildren = false
            clipToPadding = false
        }
        val gap = dpInt(6.5f)
        for (r in rows.indices) {
            val rowLayout = LinearLayout(context).apply {
                orientation = HORIZONTAL
                clipChildren = false
            }
            val row = rows[r]
            for (c in row.indices) {
                val view = makeKey(row[c])
                when (row[c].code) {
                    "key_comma" -> commaKey = view
                    "key_equals" -> equalsKey = view
                }
                rowLayout.addView(
                    view,
                    weightedKeyParams(marginEnd = if (c < row.lastIndex) gap else 0)
                )
            }
            val lp = LayoutParams(LayoutParams.MATCH_PARENT, 0, 1f).apply {
                if (r < rows.lastIndex) bottomMargin = gap
            }
            container.addView(rowLayout, lp)
        }
        addView(container, LayoutParams(LayoutParams.MATCH_PARENT, 0, 4.92f))
    }

    private fun makeKey(spec: KeySpec): CalcKeyView {
        val stoLabel = stoTargets[spec.code]
        val key = CalcKeyView(
            context = context,
            paintPool = paintPool,
            spec = spec,
            stoDisplayName = stoLabel,
            onTrigger = { code -> onKeyPress?.invoke(code) },
            onSecondaryTriggered = { secCode -> onSecondaryGestureTriggered?.invoke(secCode) },
            onStoStore = stoLabel?.let { label ->
                val engineName = label.uppercase(java.util.Locale.US)
                val callback: () -> Unit = { onStoreToVar?.invoke(engineName) }
                callback
            }
        )
        allKeys.add(key)
        keyMap[spec.code] = key
        return key
    }

    private fun weightedKeyParams(marginEnd: Int = 0): LayoutParams {
        return LayoutParams(0, LayoutParams.MATCH_PARENT, 1f).apply {
            rightMargin = marginEnd
        }
    }
}

class KeypadPaintPool(density: Float) {
    val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    val rimPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = density
    }
    val topSheenPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = density
        color = if (Theme.IS_LIGHT) 0x55FFFFFF else 0x16FFFFFF
    }
    val pressPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
        color = Theme.KEY_PRESS_OVERLAY
    }
    val flashPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
        color = Theme.SHIFT_FLASH_OVERLAY
    }
    val mainTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { textAlign = Paint.Align.CENTER }
    val hintTextPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    val glyphStrokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    val glyphFillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    val rectF = RectF()
    val scratchRect = RectF()
    val scratchPath = Path()
    val fm = Paint.FontMetrics()

    fun applyTheme() {
        pressPaint.color = Theme.KEY_PRESS_OVERLAY
        flashPaint.color = Theme.SHIFT_FLASH_OVERLAY
        topSheenPaint.color = if (Theme.IS_LIGHT) 0x55FFFFFF else 0x16FFFFFF
    }
}

enum class KeyStyle {
    VAR_X, CMPLX, SCI, NUM, NUM_SCI, NUM_ANS, OP, ACTION, EQUALS
}

enum class CustomGlyph {
    NONE, FRAC_BOX, SQRT_BOX, CBRT_BOX, NTHROOT_BOX, POW_BOX, EXP_BOX, LOG_BASE_BOX, POW10_X, INTEGRAL_BOX, SUM_BOX, PROD_BOX
}

data class KeySpec(
    val code: String,
    val style: KeyStyle,
    val primaryLabel: String,
    val primaryGlyph: CustomGlyph = CustomGlyph.NONE,
    val shiftCode: String? = null,
    val shiftLabel: String? = null,
    val shiftGlyph: CustomGlyph = CustomGlyph.NONE,
    val repeatable: Boolean = false,
    val cmplxOverride: KeySpec? = null,
    val isCmplxShiftHint: Boolean = false
)

/**
 * Slim Canvas-drawn pill button for the Touch Utility Strip above the scientific keypad.
 * Supports auto-scaling labels, 120 Hz scale feedback, active highlight,
 * direct long-press (~380ms), and swipe-up secondary gesture with gold preview (for ENG ←).
 */
private class UtilityPillView(
    context: Context,
    private val paintPool: KeypadPaintPool,
    private val primaryLabel: String,
    private val shiftLabel: String? = null,
    private val isPurpleVarAccent: Boolean = false,
    private val onTap: () -> Unit,
    private val onLongPress: (() -> Unit)? = null
) : View(context) {
    private val morphedLabel: String = if (shiftLabel != null) "$shiftLabel $primaryLabel" else primaryLabel

    var isToggledActive: Boolean = false
        set(value) {
            if (field != value) {
                field = value
                updateContentDescription()
                invalidate()
            }
        }

    var isShiftMorphed: Boolean = false
        set(value) {
            if (field != value) {
                field = value
                updateContentDescription()
                invalidate()
            }
        }

    private var isKeyPressed = false
    private var hasLongPressed = false
    private var isSwipedUp = false
    private var downRawX = 0f
    private var downRawY = 0f
    private var flashAlpha = 0f
    private var flashAnimator: ValueAnimator? = null

    private val density = context.resources.displayMetrics.density
    private fun dp(v: Float): Float = v * density

    private val bgPaint get() = paintPool.bgPaint
    private val rimPaint get() = paintPool.rimPaint
    private val pressPaint get() = paintPool.pressPaint
    private val flashPaint get() = paintPool.flashPaint
    private val textPaint get() = paintPool.mainTextPaint
    private val hintPaint get() = paintPool.hintTextPaint
    private val rectF get() = paintPool.rectF

    private val longPressRunnable = Runnable {
        if (isKeyPressed && !isSwipedUp && onLongPress != null) {
            hasLongPressed = true
            Theme.performHaptic(this, HapticFeedbackConstants.LONG_PRESS)
            triggerGoldFlash()
            onLongPress.invoke()
        }
    }

    init {
        isClickable = true
        isFocusable = true
        updateContentDescription()
    }

    private fun updateContentDescription() {
        val base = if (isShiftMorphed && shiftLabel != null) morphedLabel else primaryLabel
        contentDescription = when {
            isToggledActive -> "$base, activo"
            shiftLabel != null && !isShiftMorphed -> "$base. Pulsación larga o deslizar arriba: $shiftLabel"
            else -> base
        }
    }

    override fun performClick(): Boolean {
        super.performClick()
        if (!isEnabled) return false
        if (isShiftMorphed && shiftLabel != null && onLongPress != null) {
            onLongPress.invoke()
        } else {
            onTap()
        }
        return true
    }

    fun applyTheme() {
        invalidate()
    }

    override fun onDetachedFromWindow() {
        removeCallbacks(longPressRunnable)
        flashAnimator?.cancel()
        super.onDetachedFromWindow()
    }

    private fun triggerGoldFlash() {
        flashAnimator?.cancel()
        flashAlpha = 1f
        flashAnimator = ValueAnimator.ofFloat(1f, 0f).apply {
            duration = 240L
            interpolator = DecelerateInterpolator()
            addUpdateListener {
                flashAlpha = it.animatedValue as Float
                invalidate()
            }
            start()
        }
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (!isEnabled) return false
        val slop = dp(12f)
        val canSwipeUp = onLongPress != null && shiftLabel != null && !isShiftMorphed && !hasLongPressed
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                isKeyPressed = true
                hasLongPressed = false
                isSwipedUp = false
                downRawX = event.rawX
                downRawY = event.rawY
                animate().scaleX(0.95f).scaleY(0.95f).translationY(0f).setDuration(55L).start()
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                invalidate()
                if (onLongPress != null) {
                    postDelayed(longPressRunnable, 380L)
                }
                return true
            }

            MotionEvent.ACTION_MOVE -> {
                if (!isKeyPressed) return true
                val dyUp = downRawY - event.rawY
                val dxAbs = abs(event.rawX - downRawX)

                if (canSwipeUp) {
                    if (!isSwipedUp && dyUp >= dp(18f) && dyUp > 0.75f * dxAbs) {
                        isSwipedUp = true
                        parent?.requestDisallowInterceptTouchEvent(true)
                        removeCallbacks(longPressRunnable)
                        Theme.performHaptic(this, HapticFeedbackConstants.CLOCK_TICK)
                        animate().scaleX(0.97f).scaleY(0.97f).translationY(-dp(3f)).setDuration(75L).start()
                        invalidate()
                    } else if (isSwipedUp && dyUp < dp(10f)) {
                        isSwipedUp = false
                        animate().scaleX(0.95f).scaleY(0.95f).translationY(0f).setDuration(75L).start()
                        invalidate()
                    }
                }

                val inside = if (isSwipedUp) {
                    dxAbs <= max(width.toFloat(), dp(64f)) && event.y <= height + dp(24f)
                } else {
                    val topSlop = if (canSwipeUp && dyUp > dp(4f)) dp(56f) else slop
                    event.x >= -slop && event.x <= width + slop &&
                        event.y >= -topSlop && event.y <= height + slop
                }
                if (!inside) {
                    cancelPress()
                }
                return true
            }

            MotionEvent.ACTION_UP -> {
                removeCallbacks(longPressRunnable)
                val fireSwipeSecondary = isKeyPressed && isSwipedUp && !hasLongPressed
                val shouldTap = isKeyPressed && !hasLongPressed && !isSwipedUp
                cancelPress()
                if (fireSwipeSecondary) {
                    triggerGoldFlash()
                    onLongPress?.invoke()
                } else if (shouldTap) {
                    performClick()
                }
                return true
            }

            MotionEvent.ACTION_CANCEL -> {
                cancelPress()
                return true
            }
        }
        return super.onTouchEvent(event)
    }

    private fun cancelPress() {
        removeCallbacks(longPressRunnable)
        if (isKeyPressed || isSwipedUp) {
            isKeyPressed = false
            isSwipedUp = false
            animate().scaleX(1f).scaleY(1f).translationY(0f).setDuration(105L).start()
            invalidate()
        }
    }

    override fun onDraw(canvas: Canvas) {
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return

        val inset = dp(0.6f)
        rectF.set(inset, inset, w - inset, h - inset)
        val radius = h * 0.48f

        val morphGold = (isShiftMorphed || isSwipedUp) && shiftLabel != null
        val fill: Int
        val rim: Int
        val fg: Int
        when {
            isPurpleVarAccent -> {
                fill = Theme.X_KEY_BG; rim = Theme.X_KEY_RIM; fg = Theme.X_KEY_TEXT
            }
            morphGold -> {
                fill = Theme.SHIFT_BG; rim = Theme.SHIFT_GOLD; fg = Theme.SHIFT_GOLD
            }
            isToggledActive -> {
                fill = Theme.UTIL_PILL_ACTIVE_BG; rim = Theme.UTIL_PILL_ACTIVE_RIM; fg = Theme.ACCENT_PURPLE
            }
            else -> {
                fill = Theme.UTIL_PILL_BG; rim = Theme.UTIL_PILL_RIM; fg = Theme.UTIL_PILL_TEXT
            }
        }

        bgPaint.shader = null
        bgPaint.color = fill
        canvas.drawRoundRect(rectF, radius, radius, bgPaint)

        if (isSwipedUp) {
            flashPaint.color = Theme.SHIFT_FLASH_OVERLAY
            flashPaint.alpha = 52
            canvas.drawRoundRect(rectF, radius, radius, flashPaint)
        } else if (flashAlpha > 0.01f) {
            flashPaint.color = Theme.SHIFT_FLASH_OVERLAY
            flashPaint.alpha = (flashAlpha * 110f).toInt()
            canvas.drawRoundRect(rectF, radius, radius, flashPaint)
        }

        rimPaint.color = if (isSwipedUp || flashAlpha > 0.1f) Theme.SHIFT_GOLD else rim
        rimPaint.strokeWidth = when {
            isSwipedUp -> dp(1.4f)
            morphGold || isToggledActive || isPurpleVarAccent || flashAlpha > 0.1f -> dp(1.15f)
            else -> dp(0.85f)
        }
        canvas.drawRoundRect(rectF, radius, radius, rimPaint)

        if (isKeyPressed && !isSwipedUp) {
            pressPaint.color = Theme.KEY_PRESS_OVERLAY
            canvas.drawRoundRect(rectF, radius, radius, pressPaint)
        }

        val label = if (morphGold) morphedLabel else primaryLabel
        val isSingleVar = isPurpleVarAccent && label.length == 1
        val baseSize = if (isSingleVar) min(dp(14.5f), h * 0.48f) else min(dp(11.8f), h * 0.37f)
        textPaint.textAlign = Paint.Align.CENTER
        textPaint.textSize = baseSize
        textPaint.typeface = if (isSingleVar) AppFonts.monoItalic else AppFonts.sansSemiBold
        textPaint.color = fg
        textPaint.alpha = 255

        val maxW = w - dp(12f)
        val tw = textPaint.measureText(label)
        if (tw > maxW && maxW > 0f) {
            textPaint.textSize = baseSize * (maxW / tw)
        }
        val fm = paintPool.fm
        textPaint.getFontMetrics(fm)
        val baseline = h * 0.5f - (fm.ascent + fm.descent) * 0.5f
        canvas.drawText(label, w * 0.5f, baseline, textPaint)

        if (!morphGold && shiftLabel != null) {
            hintPaint.textAlign = Paint.Align.RIGHT
            hintPaint.typeface = AppFonts.sansBold
            hintPaint.color = Theme.SHIFT_GOLD
            hintPaint.textSize = min(dp(8.5f), h * 0.25f)
            hintPaint.alpha = 200
            hintPaint.getFontMetrics(fm)
            val hy = h * 0.28f - (fm.ascent + fm.descent) * 0.5f
            canvas.drawText(shiftLabel, w - dp(6f), hy, hintPaint)
        }
    }
}

/**
 * Single lightweight Canvas-drawn calculator key with zero nested views,
 * smooth 120 Hz scale press animation, crisp vector math glyphs,
 * direct long-press (~380ms) & swipe-up secondary invocation + gold flash,
 * and dynamic `=` / `Resolver` hero state.
 */
class CalcKeyView(
    context: Context,
    private val paintPool: KeypadPaintPool,
    val spec: KeySpec,
    private val stoDisplayName: String? = null,
    private val onTrigger: (String) -> Unit,
    private val onSecondaryTriggered: ((String) -> Unit)? = null,
    private val onStoStore: (() -> Unit)? = null
) : View(context) {
    private val stoTargetLabel: String? = stoDisplayName?.let { "→$it" }

    var stoModeActive: Boolean = false
        set(value) {
            if (field != value) {
                field = value
                cancelPress()
                updateContentDescription()
                invalidate()
            }
        }

    var dynamicPrimaryOverride: String? = null
        set(value) {
            if (field != value) {
                field = value
                updateContentDescription()
                invalidate()
            }
        }

    var isEquationMode: Boolean = false
        set(value) {
            if (field != value) {
                field = value
                updateContentDescription()
                invalidate()
            }
        }

    private var indicators = Indicators()
    private var isKeyPressed = false
    private var hasRepeated = false
    private var hasLongPressed = false
    private var isSwipedUp = false
    private var downRawX = 0f
    private var downRawY = 0f
    private var longPressFlashAlpha = 0f
    private var flashAnimator: ValueAnimator? = null

    private val density = context.resources.displayMetrics.density
    private fun dp(v: Float): Float = v * density

    private val bgPaint get() = paintPool.bgPaint
    private val rimPaint get() = paintPool.rimPaint
    private val topSheenPaint get() = paintPool.topSheenPaint
    private val pressPaint get() = paintPool.pressPaint
    private val flashPaint get() = paintPool.flashPaint
    private val mainTextPaint get() = paintPool.mainTextPaint
    private val hintTextPaint get() = paintPool.hintTextPaint
    private val glyphStrokePaint get() = paintPool.glyphStrokePaint
    private val glyphFillPaint get() = paintPool.glyphFillPaint
    private val rectF get() = paintPool.rectF
    private val scratchRect get() = paintPool.scratchRect
    private val scratchPath get() = paintPool.scratchPath
    private var equalsGradient: LinearGradient? = null
    private var resolverGradient: LinearGradient? = null

    private val activeSpec: KeySpec
        get() = if (indicators.cmplx && spec.cmplxOverride != null) spec.cmplxOverride else spec

    private val repeatRunnable = object : Runnable {
        override fun run() {
            val cur = activeSpec
            if (isKeyPressed && cur.repeatable) {
                hasRepeated = true
                Theme.performHaptic(this@CalcKeyView, HapticFeedbackConstants.CLOCK_TICK)
                onTrigger(cur.code)
                postDelayed(this, 75L)
            }
        }
    }

    private val longPressRunnable = Runnable {
        val secCode = activeSpec.shiftCode
        if (isKeyPressed && !isSwipedUp && secCode != null) {
            hasLongPressed = true
            Theme.performHaptic(this, HapticFeedbackConstants.LONG_PRESS)
            triggerGoldFlash()
            dispatchSecondary(secCode)
        }
    }

    init {
        isClickable = true
        isFocusable = true
        updateContentDescription()
    }

    private fun glyphDescription(glyph: CustomGlyph): String = when (glyph) {
        CustomGlyph.FRAC_BOX -> "Fracción"
        CustomGlyph.SQRT_BOX -> "Raíz cuadrada"
        CustomGlyph.CBRT_BOX -> "Raíz cúbica"
        CustomGlyph.NTHROOT_BOX -> "Raíz enésima"
        CustomGlyph.POW_BOX -> "Potencia"
        CustomGlyph.EXP_BOX -> "Exponencial"
        CustomGlyph.LOG_BASE_BOX -> "Logaritmo en base"
        CustomGlyph.POW10_X -> "Por diez elevado a"
        CustomGlyph.INTEGRAL_BOX -> "Integral definida"
        CustomGlyph.SUM_BOX -> "Sumatorio"
        CustomGlyph.PROD_BOX -> "Productorio"
        CustomGlyph.NONE -> ""
    }

    private fun keyCodeFallbackLabel(code: String): String = when (code) {
        "key_dir0" -> "Cursor arriba"
        "key_dir1" -> "Cursor abajo"
        "key_dir2" -> "Cursor derecha"
        "key_dir3" -> "Cursor izquierda"
        "key_del" -> "Borrar"
        "key_ac" -> "Limpiar todo"
        "key_undo" -> "Deshacer"
        "key_shift" -> "Shift"
        "key_equals" -> "Igual"
        "key_ans" -> "Respuesta anterior"
        "key_SD" -> "Alternar exacto y decimal"
        "key_comma" -> "Separador decimal"
        else -> code.removePrefix("key_")
    }

    private fun updateContentDescription() {
        val cur = activeSpec
        contentDescription = when {
            stoModeActive && stoDisplayName != null -> "Guardar en $stoDisplayName"
            cur.style == KeyStyle.EQUALS && isEquationMode -> "Resolver ecuación"
            indicators.shift && cur.shiftCode != null -> {
                val sl = cur.shiftLabel?.takeIf { it.isNotBlank() }
                    ?: glyphDescription(cur.shiftGlyph).ifEmpty { keyCodeFallbackLabel(cur.shiftCode) }
                sl
            }
            else -> {
                val base = (dynamicPrimaryOverride ?: cur.primaryLabel)
                    .takeIf { it.isNotBlank() }
                    ?: glyphDescription(cur.primaryGlyph).ifEmpty { keyCodeFallbackLabel(cur.code) }
                val sec = cur.shiftLabel?.takeIf { it.isNotBlank() && cur.shiftCode != null }
                if (sec != null) "$base. Secundaria: $sec" else base
            }
        }
    }

    override fun performClick(): Boolean {
        super.performClick()
        if (stoModeActive) {
            if (stoDisplayName == null) return false
            onStoStore?.invoke()
            return true
        }
        onTrigger(activeSpec.code)
        return true
    }

    fun applyTheme() {
        rebuildGradients(width, height)
        invalidate()
    }

    private fun rebuildGradients(w: Int, h: Int) {
        if (activeSpec.style == KeyStyle.EQUALS && w > 0 && h > 0) {
            equalsGradient = LinearGradient(
                0f, 0f, w.toFloat(), h.toFloat(),
                Theme.EQUALS_START, Theme.EQUALS_END, Shader.TileMode.CLAMP
            )
            resolverGradient = LinearGradient(
                0f, 0f, w.toFloat(), h.toFloat(),
                Theme.RESOLVER_START, Theme.RESOLVER_END, Shader.TileMode.CLAMP
            )
        }
    }

    override fun onDetachedFromWindow() {
        removeCallbacks(repeatRunnable)
        removeCallbacks(longPressRunnable)
        flashAnimator?.cancel()
        super.onDetachedFromWindow()
    }

    fun updateIndicators(newIndicators: Indicators) {
        val cur = activeSpec
        val cmplxAffects = spec.cmplxOverride != null && newIndicators.cmplx != indicators.cmplx
        val shiftAffects = newIndicators.shift != indicators.shift && (
            cur.shiftCode != null ||
            cur.shiftLabel != null ||
            cur.shiftGlyph != CustomGlyph.NONE ||
            (cur.code != "key_equals" && cur.code != "key_ac" && cur.code != "key_del")
        )
        indicators = newIndicators
        if (cmplxAffects || shiftAffects) {
            updateContentDescription()
            invalidate()
        }
    }

    private fun dispatchSecondary(secCode: String) {
        if (indicators.shift) {
            onTrigger(activeSpec.code)
        } else {
            onTrigger(secCode)
        }
        onSecondaryTriggered?.invoke(secCode)
    }

    private fun triggerGoldFlash() {
        flashAnimator?.cancel()
        longPressFlashAlpha = 1f
        flashAnimator = ValueAnimator.ofFloat(1f, 0f).apply {
            duration = 250L
            interpolator = DecelerateInterpolator()
            addUpdateListener {
                longPressFlashAlpha = it.animatedValue as Float
                invalidate()
            }
            start()
        }
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        rebuildGradients(w, h)
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (stoModeActive) {
            if (stoDisplayName == null) return false
            val slop = dp(14f)
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    isKeyPressed = true
                    hasRepeated = false
                    hasLongPressed = false
                    isSwipedUp = false
                    animate().scaleX(0.94f).scaleY(0.94f).translationY(0f).setDuration(55L).start()
                    Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                    invalidate()
                    return true
                }
                MotionEvent.ACTION_MOVE -> {
                    if (!isKeyPressed) return true
                    val inside = event.x >= -slop && event.x <= width + slop &&
                        event.y >= -slop && event.y <= height + slop
                    if (!inside) cancelPress()
                    return true
                }
                MotionEvent.ACTION_UP -> {
                    val fire = isKeyPressed
                    cancelPress()
                    if (fire) performClick()
                    return true
                }
                MotionEvent.ACTION_CANCEL -> {
                    cancelPress()
                    return true
                }
            }
            return true
        }

        val cur = activeSpec
        val slop = dp(14f)
        val canSwipeUp = cur.shiftCode != null && !indicators.shift && !hasLongPressed
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                isKeyPressed = true
                hasRepeated = false
                hasLongPressed = false
                isSwipedUp = false
                downRawX = event.rawX
                downRawY = event.rawY
                animate().scaleX(0.94f).scaleY(0.94f).translationY(0f).setDuration(55L).start()
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                invalidate()
                if (cur.repeatable) {
                    postDelayed(repeatRunnable, 360L)
                } else if (cur.shiftCode != null) {
                    postDelayed(longPressRunnable, 380L)
                }
                return true
            }

            MotionEvent.ACTION_MOVE -> {
                if (!isKeyPressed) return true
                val dyUp = downRawY - event.rawY
                val dxAbs = abs(event.rawX - downRawX)

                if (canSwipeUp) {
                    if (!isSwipedUp && dyUp >= dp(18f) && dyUp > 0.75f * dxAbs) {
                        isSwipedUp = true
                        parent?.requestDisallowInterceptTouchEvent(true)
                        removeCallbacks(longPressRunnable)
                        Theme.performHaptic(this, HapticFeedbackConstants.CLOCK_TICK)
                        animate().scaleX(0.97f).scaleY(0.97f).translationY(-dp(3f)).setDuration(75L).start()
                        invalidate()
                    } else if (isSwipedUp && dyUp < dp(10f)) {
                        isSwipedUp = false
                        animate().scaleX(0.94f).scaleY(0.94f).translationY(0f).setDuration(75L).start()
                        invalidate()
                    }
                }

                val inside = if (isSwipedUp) {
                    dxAbs <= max(width.toFloat(), dp(64f)) && event.y <= height + dp(24f)
                } else {
                    val topSlop = if (canSwipeUp && dyUp > dp(4f)) dp(56f) else slop
                    event.x >= -slop && event.x <= width + slop &&
                        event.y >= -topSlop && event.y <= height + slop
                }
                if (!inside) {
                    cancelPress()
                }
                return true
            }

            MotionEvent.ACTION_UP -> {
                removeCallbacks(repeatRunnable)
                removeCallbacks(longPressRunnable)
                val fireSwipeSecondary = isKeyPressed && isSwipedUp && !hasLongPressed
                val shouldFirePrimary = isKeyPressed && !hasRepeated && !hasLongPressed && !isSwipedUp
                cancelPress()
                if (fireSwipeSecondary) {
                    cur.shiftCode?.let { secCode ->
                        triggerGoldFlash()
                        dispatchSecondary(secCode)
                    }
                } else if (shouldFirePrimary) {
                    performClick()
                }
                return true
            }

            MotionEvent.ACTION_CANCEL -> {
                cancelPress()
                return true
            }
        }
        return super.onTouchEvent(event)
    }

    private fun cancelPress() {
        removeCallbacks(repeatRunnable)
        removeCallbacks(longPressRunnable)
        if (isKeyPressed || isSwipedUp) {
            isKeyPressed = false
            isSwipedUp = false
            animate().scaleX(1f).scaleY(1f).translationY(0f).setDuration(110L).start()
            invalidate()
        }
    }

    override fun onDraw(canvas: Canvas) {
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return

        val cur = activeSpec
        val radius = when (cur.style) {
            KeyStyle.VAR_X, KeyStyle.CMPLX, KeyStyle.SCI -> dp(12.5f)
            else -> dp(14f)
        }
        rectF.set(dp(0.6f), dp(0.6f), w - dp(0.6f), h - dp(0.6f))

        val stoLabel = stoTargetLabel
        if (stoModeActive && stoLabel != null) {
            bgPaint.shader = null
            bgPaint.color = Theme.SHIFT_BG
            canvas.drawRoundRect(rectF, radius, radius, bgPaint)
            rimPaint.color = Theme.SHIFT_GOLD
            rimPaint.strokeWidth = dp(1.35f)
            canvas.drawRoundRect(rectF, radius, radius, rimPaint)
            if (isKeyPressed) {
                pressPaint.color = Theme.KEY_PRESS_OVERLAY
                canvas.drawRoundRect(rectF, radius, radius, pressPaint)
            }
            mainTextPaint.textAlign = Paint.Align.CENTER
            mainTextPaint.color = Theme.SHIFT_GOLD
            mainTextPaint.alpha = 255
            mainTextPaint.typeface = AppFonts.monoBold
            mainTextPaint.textSize = min(dp(18f), h * 0.36f)
            val fm = paintPool.fm
            mainTextPaint.getFontMetrics(fm)
            val baseline = h * 0.51f - (fm.ascent + fm.descent) * 0.5f
            canvas.drawText(stoLabel, w * 0.5f, baseline, mainTextPaint)
            return
        }

        val shiftOn = indicators.shift && !stoModeActive
        val hasSecondaryVisual = cur.shiftLabel != null || cur.shiftGlyph != CustomGlyph.NONE
        val morphShift = ((shiftOn && cur.code != "key_ac") || isSwipedUp) && hasSecondaryVisual
        val dimmed = !stoModeActive && shiftOn && !morphShift &&
            cur.code != "key_equals" && cur.code != "key_ac" && cur.code != "key_del"

        // 1. Background & rim
        if (cur.style == KeyStyle.EQUALS && !morphShift) {
            if (equalsGradient == null) rebuildGradients(width, height)
            bgPaint.shader = if (isEquationMode) resolverGradient else equalsGradient
            canvas.drawRoundRect(rectF, radius, radius, bgPaint)
            bgPaint.shader = null
            if (isEquationMode) {
                rimPaint.color = 0x77E6D6FF
                rimPaint.strokeWidth = dp(1.1f)
                canvas.drawRoundRect(rectF, radius, radius, rimPaint)
            }
        } else {
            bgPaint.shader = null
            val fillColor: Int
            val rimColor: Int
            when {
                isSwipedUp -> { fillColor = Theme.SHIFT_BG; rimColor = Theme.SHIFT_GOLD }
                morphShift -> { fillColor = Theme.SHIFT_BG; rimColor = Theme.SHIFT_BORDER }
                else -> when (cur.style) {
                    KeyStyle.VAR_X -> { fillColor = Theme.SCI_KEY; rimColor = Theme.SCI_KEY_RIM }
                    KeyStyle.CMPLX -> { fillColor = Theme.CMPLX_BG; rimColor = Theme.CMPLX_BORDER }
                    KeyStyle.SCI -> {
                        fillColor = Theme.SCI_KEY
                        rimColor = if (cur.isCmplxShiftHint) Theme.CMPLX_BORDER else Theme.SCI_KEY_RIM
                    }
                    KeyStyle.NUM, KeyStyle.NUM_SCI, KeyStyle.NUM_ANS -> { fillColor = Theme.NUM_KEY; rimColor = Theme.NUM_KEY_RIM }
                    KeyStyle.OP -> { fillColor = Theme.OP_KEY; rimColor = Theme.OP_KEY_RIM }
                    KeyStyle.ACTION -> { fillColor = Theme.ACTION_KEY; rimColor = Theme.ACTION_KEY_RIM }
                    KeyStyle.EQUALS -> { fillColor = Theme.EQUALS_END; rimColor = Color.TRANSPARENT }
                }
            }
            bgPaint.color = fillColor
            canvas.drawRoundRect(rectF, radius, radius, bgPaint)

            if (isSwipedUp) {
                flashPaint.color = Theme.SHIFT_FLASH_OVERLAY
                flashPaint.alpha = 56
                canvas.drawRoundRect(rectF, radius, radius, flashPaint)
            } else if (longPressFlashAlpha > 0.01f) {
                flashPaint.color = Theme.SHIFT_FLASH_OVERLAY
                flashPaint.alpha = (longPressFlashAlpha * 120f).toInt()
                canvas.drawRoundRect(rectF, radius, radius, flashPaint)
            }

            rimPaint.color = if (isSwipedUp || longPressFlashAlpha > 0.1f) Theme.SHIFT_GOLD else rimColor
            rimPaint.strokeWidth = when {
                isSwipedUp -> dp(1.55f)
                morphShift || longPressFlashAlpha > 0.1f -> dp(1.3f)
                cur.style == KeyStyle.CMPLX || cur.isCmplxShiftHint -> dp(1.1f)
                else -> dp(0.9f)
            }
            canvas.drawRoundRect(rectF, radius, radius, rimPaint)

            canvas.drawLine(
                rectF.left + radius * 0.7f,
                rectF.top + dp(0.8f),
                rectF.right - radius * 0.7f,
                rectF.top + dp(0.8f),
                topSheenPaint
            )
        }

        if (isKeyPressed && !isSwipedUp) {
            pressPaint.color = Theme.KEY_PRESS_OVERLAY
            canvas.drawRoundRect(rectF, radius, radius, pressPaint)
        }

        val contentAlpha = when {
            stoModeActive -> 92
            dimmed -> 104
            else -> 255
        }

        // 2. Content: Swipe-Up Preview state vs Normal state
        if (morphShift) {
            val topLabel = if (cur.style == KeyStyle.EQUALS && isEquationMode) {
                "Resolver"
            } else {
                dynamicPrimaryOverride ?: cur.primaryLabel
            }
            drawTopMutedSubLabel(canvas, w, h, topLabel)
            val mainY = h * 0.62f
            if (cur.shiftGlyph != CustomGlyph.NONE) {
                drawCustomGlyph(canvas, cur.shiftGlyph, w * 0.5f, mainY, h, Theme.SHIFT_GOLD, 255)
            } else {
                val sLabel = cur.shiftLabel ?: ""
                drawMainLabel(canvas, cur, sLabel, w * 0.5f, mainY, h, Theme.SHIFT_GOLD, 255, isCompact = sLabel.length >= 4)
            }
        } else {
            val hasShiftHint = drawShiftHint(canvas, cur, w, h, contentAlpha)
            val centerY = if (hasShiftHint) h * 0.61f else h * 0.51f
            val mainColor = when (cur.style) {
                KeyStyle.EQUALS -> Color.WHITE
                KeyStyle.VAR_X -> Theme.TEXT_PRIMARY
                KeyStyle.CMPLX -> Theme.CMPLX_CYAN
                KeyStyle.ACTION -> Theme.ACTION_TEXT
                KeyStyle.OP -> Theme.OP_KEY_TEXT
                KeyStyle.NUM_ANS -> Theme.ACCENT_PURPLE
                else -> Theme.TEXT_PRIMARY
            }

            if (cur.primaryGlyph != CustomGlyph.NONE) {
                drawCustomGlyph(canvas, cur.primaryGlyph, w * 0.5f, centerY, h, mainColor, contentAlpha)
            } else if (cur.style == KeyStyle.EQUALS && isEquationMode) {
                drawMainLabel(canvas, cur, "Resolver", w * 0.5f, centerY, h, Color.WHITE, 255, isResolver = true)
            } else {
                val label = dynamicPrimaryOverride ?: cur.primaryLabel
                val isLarge = cur.style == KeyStyle.NUM || cur.style == KeyStyle.OP ||
                    cur.style == KeyStyle.EQUALS || cur.style == KeyStyle.VAR_X
                val isCompact = label.length >= 4
                drawMainLabel(
                    canvas = canvas,
                    cur = cur,
                    label = label,
                    cx = w * 0.5f,
                    cy = centerY,
                    h = h,
                    color = mainColor,
                    alpha = contentAlpha,
                    isLarge = isLarge,
                    isCompact = isCompact
                )
            }
        }
    }

    private fun drawTopMutedSubLabel(canvas: Canvas, w: Float, h: Float, label: String) {
        if (label.isEmpty() || label == "□/□") return
        hintTextPaint.typeface = AppFonts.sansSemiBold
        hintTextPaint.textSize = min(dp(9.6f), h * 0.19f)
        hintTextPaint.color = Theme.TEXT_MUTED
        hintTextPaint.alpha = 185
        hintTextPaint.textAlign = Paint.Align.CENTER
        val fm = paintPool.fm
        hintTextPaint.getFontMetrics(fm)
        val y = h * 0.24f - (fm.ascent + fm.descent) * 0.5f
        canvas.drawText(label, w * 0.5f, y, hintTextPaint)
    }

    private fun drawShiftHint(canvas: Canvas, cur: KeySpec, w: Float, h: Float, contentAlpha: Int): Boolean {
        val hint = cur.shiftLabel ?: return false
        hintTextPaint.typeface = AppFonts.sansSemiBold
        hintTextPaint.textSize = min(dp(9.8f), h * 0.20f)
        hintTextPaint.color = when {
            cur.isCmplxShiftHint -> Theme.CMPLX_CYAN
            cur.style == KeyStyle.EQUALS -> 0xFFFCE39D.toInt()
            else -> Theme.SHIFT_GOLD
        }
        hintTextPaint.alpha = if (cur.style == KeyStyle.EQUALS) 245 else (contentAlpha * 0.85f).toInt()
        hintTextPaint.textAlign = Paint.Align.CENTER
        val fm = paintPool.fm
        hintTextPaint.getFontMetrics(fm)
        val y = h * 0.23f - (fm.ascent + fm.descent) * 0.5f
        canvas.drawText(hint, w * 0.5f, y, hintTextPaint)
        return true
    }

    private fun drawMainLabel(
        canvas: Canvas,
        cur: KeySpec,
        label: String,
        cx: Float,
        cy: Float,
        h: Float,
        color: Int,
        alpha: Int,
        isLarge: Boolean = false,
        isCompact: Boolean = false,
        isResolver: Boolean = false
    ) {
        val isCmplxI = cur.style == KeyStyle.CMPLX && cur.primaryLabel == "i"
        val size = when {
            isResolver -> min(dp(14.5f), h * 0.27f)
            cur.style == KeyStyle.EQUALS -> min(dp(25f), h * 0.46f)
            cur.style == KeyStyle.VAR_X || isCmplxI -> min(dp(22.5f), h * 0.44f)
            cur.style == KeyStyle.OP -> min(dp(23.5f), h * 0.44f)
            isLarge -> min(dp(21.5f), h * 0.41f)
            isCompact -> min(dp(14f), h * 0.29f)
            else -> min(dp(16f), h * 0.34f)
        }
        mainTextPaint.textAlign = Paint.Align.CENTER
        mainTextPaint.textSize = size
        mainTextPaint.typeface = when {
            isResolver -> AppFonts.sansBold
            cur.style == KeyStyle.VAR_X || isCmplxI -> AppFonts.monoItalic
            cur.style == KeyStyle.CMPLX -> AppFonts.sansSemiBold
            cur.style == KeyStyle.NUM || cur.style == KeyStyle.OP || cur.style == KeyStyle.EQUALS -> AppFonts.sansSemiBold
            else -> AppFonts.sansMedium
        }
        mainTextPaint.color = color
        mainTextPaint.alpha = alpha

        val maxW = width - dp(10f)
        val tw = mainTextPaint.measureText(label)
        if (tw > maxW && maxW > 0f) {
            mainTextPaint.textSize = size * (maxW / tw)
        }
        val fm = paintPool.fm
        mainTextPaint.getFontMetrics(fm)
        val baseline = cy - (fm.ascent + fm.descent) * 0.5f
        canvas.drawText(label, cx, baseline, mainTextPaint)
    }

    private fun drawCustomGlyph(
        canvas: Canvas,
        glyph: CustomGlyph,
        cx: Float,
        cy: Float,
        h: Float,
        color: Int,
        alpha: Int
    ) {
        val unit = min(dp(17f), h * 0.34f)
        glyphStrokePaint.color = color
        glyphStrokePaint.alpha = alpha
        glyphStrokePaint.strokeWidth = maxOf(dp(1.4f), unit * 0.095f)
        glyphFillPaint.color = color
        glyphFillPaint.alpha = (alpha * 0.20f).toInt()

        when (glyph) {
            CustomGlyph.FRAC_BOX -> {
                val boxW = unit * 0.58f
                val boxH = unit * 0.44f
                val barW = unit * 1.15f
                val gap = unit * 0.22f
                val cr = unit * 0.12f

                scratchRect.set(cx - boxW * 0.5f, cy - gap - boxH, cx + boxW * 0.5f, cy - gap)
                canvas.drawRoundRect(scratchRect, cr, cr, glyphFillPaint)
                canvas.drawRoundRect(scratchRect, cr, cr, glyphStrokePaint)

                canvas.drawLine(cx - barW * 0.5f, cy, cx + barW * 0.5f, cy, glyphStrokePaint)

                scratchRect.set(cx - boxW * 0.5f, cy + gap, cx + boxW * 0.5f, cy + gap + boxH)
                canvas.drawRoundRect(scratchRect, cr, cr, glyphFillPaint)
                canvas.drawRoundRect(scratchRect, cr, cr, glyphStrokePaint)
            }

            CustomGlyph.SQRT_BOX, CustomGlyph.CBRT_BOX, CustomGlyph.NTHROOT_BOX -> {
                val boxW = unit * 0.56f
                val boxH = unit * 0.56f
                val hookW = unit * 0.58f
                val idxExtra = if (glyph != CustomGlyph.SQRT_BOX) unit * 0.28f else 0f
                val totalW = idxExtra + hookW + boxW + unit * 0.14f
                val startX = cx - totalW * 0.5f + idxExtra
                val topY = cy - unit * 0.46f
                val botY = cy + unit * 0.44f

                if (glyph != CustomGlyph.SQRT_BOX) {
                    val idxLabel = if (glyph == CustomGlyph.CBRT_BOX) "3" else "n"
                    mainTextPaint.textSize = unit * 0.56f
                    mainTextPaint.typeface = AppFonts.sansBold
                    mainTextPaint.color = color
                    mainTextPaint.alpha = alpha
                    canvas.drawText(idxLabel, startX - unit * 0.04f, cy - unit * 0.10f, mainTextPaint)
                }

                scratchPath.reset()
                scratchPath.moveTo(startX, cy + unit * 0.04f)
                scratchPath.lineTo(startX + hookW * 0.20f, cy - unit * 0.02f)
                scratchPath.lineTo(startX + hookW * 0.46f, botY)
                scratchPath.lineTo(startX + hookW, topY)
                scratchPath.lineTo(startX + hookW + boxW + unit * 0.14f, topY)
                canvas.drawPath(scratchPath, glyphStrokePaint)

                val bx = startX + hookW + unit * 0.08f
                val by = topY + unit * 0.24f
                scratchRect.set(bx, by, bx + boxW, by + boxH)
                canvas.drawRoundRect(scratchRect, unit * 0.12f, unit * 0.12f, glyphFillPaint)
                canvas.drawRoundRect(scratchRect, unit * 0.12f, unit * 0.12f, glyphStrokePaint)
            }

            CustomGlyph.POW_BOX, CustomGlyph.EXP_BOX -> {
                val baseChar = if (glyph == CustomGlyph.EXP_BOX) "e" else "x"
                mainTextPaint.textSize = unit * 1.05f
                mainTextPaint.typeface = AppFonts.monoItalic
                mainTextPaint.color = color
                mainTextPaint.alpha = alpha
                val bw = mainTextPaint.measureText(baseChar)
                val boxSize = unit * 0.48f
                val totalW = bw + unit * 0.10f + boxSize
                val baseX = cx - totalW * 0.5f + bw * 0.5f
                mainTextPaint.textAlign = Paint.Align.CENTER
                val fm = paintPool.fm
                mainTextPaint.getFontMetrics(fm)
                canvas.drawText(baseChar, baseX, cy + unit * 0.14f - (fm.ascent + fm.descent) * 0.5f, mainTextPaint)

                val bx = cx - totalW * 0.5f + bw + unit * 0.10f
                val by = cy - unit * 0.50f
                scratchRect.set(bx, by, bx + boxSize, by + boxSize)
                canvas.drawRoundRect(scratchRect, unit * 0.12f, unit * 0.12f, glyphFillPaint)
                canvas.drawRoundRect(scratchRect, unit * 0.12f, unit * 0.12f, glyphStrokePaint)
            }

            CustomGlyph.LOG_BASE_BOX -> {
                mainTextPaint.textSize = unit * 0.82f
                mainTextPaint.typeface = AppFonts.sansMedium
                mainTextPaint.color = color
                mainTextPaint.alpha = alpha
                val lw = mainTextPaint.measureText("log")
                val subBox = unit * 0.36f
                val argBox = unit * 0.48f
                val totalW = lw + unit * 0.06f + subBox + unit * 0.12f + argBox
                val startX = cx - totalW * 0.5f
                mainTextPaint.textAlign = Paint.Align.CENTER
                val fm = paintPool.fm
                mainTextPaint.getFontMetrics(fm)
                val baseY = cy - (fm.ascent + fm.descent) * 0.5f
                canvas.drawText("log", startX + lw * 0.5f, baseY, mainTextPaint)

                val sx = startX + lw + unit * 0.04f
                val sy = cy + unit * 0.06f
                scratchRect.set(sx, sy, sx + subBox, sy + subBox)
                canvas.drawRoundRect(scratchRect, unit * 0.10f, unit * 0.10f, glyphFillPaint)
                canvas.drawRoundRect(scratchRect, unit * 0.10f, unit * 0.10f, glyphStrokePaint)

                val ax = sx + subBox + unit * 0.12f
                val ay = cy - argBox * 0.52f
                scratchRect.set(ax, ay, ax + argBox, ay + argBox)
                canvas.drawRoundRect(scratchRect, unit * 0.10f, unit * 0.10f, glyphFillPaint)
                canvas.drawRoundRect(scratchRect, unit * 0.10f, unit * 0.10f, glyphStrokePaint)
            }

            CustomGlyph.POW10_X -> {
                val baseSize = min(dp(15.5f), h * 0.30f)
                val supSize = baseSize * 0.68f
                mainTextPaint.textSize = baseSize
                mainTextPaint.typeface = AppFonts.sansSemiBold
                mainTextPaint.color = color
                mainTextPaint.alpha = alpha
                val mainStr = "×10"
                val mw = mainTextPaint.measureText(mainStr)

                mainTextPaint.textSize = supSize
                mainTextPaint.typeface = AppFonts.monoItalic
                val sw = mainTextPaint.measureText("x")
                val totalW = mw + dp(1.5f) + sw
                val startX = cx - totalW * 0.5f

                mainTextPaint.textSize = baseSize
                mainTextPaint.typeface = AppFonts.sansSemiBold
                mainTextPaint.textAlign = Paint.Align.CENTER
                val fm = paintPool.fm
                mainTextPaint.getFontMetrics(fm)
                val baseline = cy + baseSize * 0.08f - (fm.ascent + fm.descent) * 0.5f
                canvas.drawText(mainStr, startX + mw * 0.5f, baseline, mainTextPaint)

                mainTextPaint.textSize = supSize
                mainTextPaint.typeface = AppFonts.monoItalic
                mainTextPaint.color = Theme.ACCENT_PURPLE
                mainTextPaint.alpha = alpha
                canvas.drawText("x", startX + mw + dp(1.5f) + sw * 0.5f, baseline - baseSize * 0.42f, mainTextPaint)
            }

            CustomGlyph.INTEGRAL_BOX -> {
                val symW = unit * 0.42f
                val boxSize = unit * 0.50f
                val totalW = symW + unit * 0.16f + boxSize
                val sx = cx - totalW * 0.5f
                val topY = cy - unit * 0.52f
                val botY = cy + unit * 0.52f

                scratchPath.reset()
                scratchPath.moveTo(sx + symW * 0.90f, topY + unit * 0.06f)
                scratchPath.cubicTo(
                    sx + symW * 0.55f, topY - unit * 0.04f,
                    sx + symW * 0.55f, cy,
                    sx + symW * 0.48f, cy
                )
                scratchPath.cubicTo(
                    sx + symW * 0.40f, botY,
                    sx + symW * 0.40f, botY + unit * 0.04f,
                    sx + symW * 0.10f, botY - unit * 0.06f
                )
                canvas.drawPath(scratchPath, glyphStrokePaint)

                val bx = sx + symW + unit * 0.16f
                val by = cy - boxSize * 0.5f
                scratchRect.set(bx, by, bx + boxSize, by + boxSize)
                canvas.drawRoundRect(scratchRect, unit * 0.12f, unit * 0.12f, glyphFillPaint)
                canvas.drawRoundRect(scratchRect, unit * 0.12f, unit * 0.12f, glyphStrokePaint)
            }

            CustomGlyph.SUM_BOX -> {
                val symW = unit * 0.56f
                val boxSize = unit * 0.48f
                val gap = unit * 0.16f
                val totalW = symW + gap + boxSize
                val sx = cx - totalW * 0.5f
                val topY = cy - unit * 0.44f
                val botY = cy + unit * 0.44f

                scratchPath.reset()
                scratchPath.moveTo(sx + symW, topY + unit * 0.11f)
                scratchPath.lineTo(sx + symW, topY)
                scratchPath.lineTo(sx, topY)
                scratchPath.lineTo(sx + symW * 0.55f, cy)
                scratchPath.lineTo(sx, botY)
                scratchPath.lineTo(sx + symW, botY)
                scratchPath.lineTo(sx + symW, botY - unit * 0.11f)
                canvas.drawPath(scratchPath, glyphStrokePaint)

                val bx = sx + symW + gap
                val by = cy - boxSize * 0.5f
                scratchRect.set(bx, by, bx + boxSize, by + boxSize)
                canvas.drawRoundRect(scratchRect, unit * 0.12f, unit * 0.12f, glyphFillPaint)
                canvas.drawRoundRect(scratchRect, unit * 0.12f, unit * 0.12f, glyphStrokePaint)
            }

            CustomGlyph.PROD_BOX -> {
                val symW = unit * 0.60f
                val boxSize = unit * 0.48f
                val gap = unit * 0.16f
                val totalW = symW + gap + boxSize
                val sx = cx - totalW * 0.5f
                val topY = cy - unit * 0.44f
                val botY = cy + unit * 0.44f
                val leftLegX = sx + symW * 0.22f
                val rightLegX = sx + symW * 0.78f
                val foot = symW * 0.14f

                scratchPath.reset()
                scratchPath.moveTo(sx, topY)
                scratchPath.lineTo(sx + symW, topY)
                scratchPath.moveTo(leftLegX, topY)
                scratchPath.lineTo(leftLegX, botY)
                scratchPath.moveTo(leftLegX - foot, botY)
                scratchPath.lineTo(leftLegX + foot, botY)
                scratchPath.moveTo(rightLegX, topY)
                scratchPath.lineTo(rightLegX, botY)
                scratchPath.moveTo(rightLegX - foot, botY)
                scratchPath.lineTo(rightLegX + foot, botY)
                canvas.drawPath(scratchPath, glyphStrokePaint)

                val bx = sx + symW + gap
                val by = cy - boxSize * 0.5f
                scratchRect.set(bx, by, bx + boxSize, by + boxSize)
                canvas.drawRoundRect(scratchRect, unit * 0.12f, unit * 0.12f, glyphFillPaint)
                canvas.drawRoundRect(scratchRect, unit * 0.12f, unit * 0.12f, glyphStrokePaint)
            }

            CustomGlyph.NONE -> Unit
        }
    }
}
