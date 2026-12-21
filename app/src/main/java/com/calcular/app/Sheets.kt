package com.calcular.app

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.text.Editable
import android.text.InputType
import android.text.TextUtils
import android.text.TextWatcher
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.View
import android.view.animation.DecelerateInterpolator
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.text.Normalizer
import java.util.Locale

/**
 * Smooth animated Purple Toggle Switch drawn natively on Canvas.
 */
class PurpleToggleSwitch(context: Context) : View(context) {

    var onCheckedChange: ((Boolean) -> Unit)? = null

    var isChecked: Boolean = false
        private set

    private var progress = 0f
    private var animator: ValueAnimator? = null
    private val density = context.resources.displayMetrics.density
    private fun dp(v: Float): Float = v * density

    private val trackPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(1.2f)
    }
    private val thumbPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
        color = Color.WHITE
    }
    private val rectF = RectF()

    init {
        isClickable = true
        isFocusable = true
        setOnClickListener {
            performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
            setChecked(!isChecked, animate = true)
            onCheckedChange?.invoke(isChecked)
        }
    }

    fun setChecked(checked: Boolean, animate: Boolean = false) {
        if (isChecked == checked && !animate) {
            progress = if (checked) 1f else 0f
            invalidate()
            return
        }
        isChecked = checked
        animator?.cancel()
        val target = if (checked) 1f else 0f
        if (animate) {
            animator = ValueAnimator.ofFloat(progress, target).apply {
                duration = 160L
                interpolator = DecelerateInterpolator()
                addUpdateListener {
                    progress = it.animatedValue as Float
                    invalidate()
                }
                start()
            }
        } else {
            progress = target
            invalidate()
        }
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        setMeasuredDimension(dp(46f).toInt(), dp(26f).toInt())
    }

    override fun onDraw(canvas: Canvas) {
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return

        val pad = dp(1f)
        rectF.set(pad, pad, w - pad, h - pad)
        val r = (h - pad * 2f) * 0.5f

        trackPaint.color = blendColor(Theme.PILL_IDLE_BG, Theme.EQUALS_END, progress)
        canvas.drawRoundRect(rectF, r, r, trackPaint)

        strokePaint.color = blendColor(Theme.PILL_IDLE_BORDER, Theme.ACCENT_PURPLE, progress)
        canvas.drawRoundRect(rectF, r, r, strokePaint)

        val thumbR = r - dp(3.2f)
        val minCx = pad + r
        val maxCx = w - pad - r
        val cx = minCx + (maxCx - minCx) * progress
        val cy = h * 0.5f
        thumbPaint.color = blendColor(Theme.TEXT_SECONDARY, Color.WHITE, progress)
        canvas.drawCircle(cx, cy, thumbR, thumbPaint)
    }

    private fun blendColor(from: Int, to: Int, t: Float): Int {
        val clamped = t.coerceIn(0f, 1f)
        val a = (Color.alpha(from) + (Color.alpha(to) - Color.alpha(from)) * clamped).toInt()
        val r = (Color.red(from) + (Color.red(to) - Color.red(from)) * clamped).toInt()
        val g = (Color.green(from) + (Color.green(to) - Color.green(from)) * clamped).toInt()
        val b = (Color.blue(from) + (Color.blue(to) - Color.blue(from)) * clamped).toInt()
        return Color.argb(a, r, g, b)
    }
}

/**
 * Sleek floating inline 1-tap hyperbolic popup bar directly above the utility strip:
 * `sinh | cosh | tanh | sinh⁻¹ | cosh⁻¹ | tanh⁻¹`
 */
class HypPopupBar(context: Context) : LinearLayout(context) {

    var onSelectKey: ((String) -> Unit)? = null
    var onVisibilityChanged: ((Boolean) -> Unit)? = null

    var isOpen: Boolean = false
        private set

    private val density = context.resources.displayMetrics.density
    private fun dp(v: Float): Float = v * density
    private fun dpInt(v: Float): Int = (v * density).toInt()

    init {
        orientation = HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        visibility = GONE
        isClickable = true
        isFocusable = true
        elevation = dp(10f)
        setPadding(dpInt(6f), dpInt(6f), dpInt(6f), dpInt(6f))
        background = Theme.roundedDrawable(
            fillColor = Theme.CARD_ELEVATED,
            radiusPx = dp(16f),
            strokeWidthPx = dpInt(1.2f),
            strokeColor = Theme.ACCENT_PURPLE_BORDER
        )

        val items = listOf(
            Pair("sinh", "key_sinh"),
            Pair("cosh", "key_cosh"),
            Pair("tanh", "key_tanh"),
            Pair("sinh⁻¹", "key_asinh"),
            Pair("cosh⁻¹", "key_acosh"),
            Pair("tanh⁻¹", "key_atanh")
        )
        val gap = dpInt(4f)
        for (i in items.indices) {
            val (label, keyCode) = items[i]
            val btn = TextView(context).apply {
                text = label
                typeface = AppFonts.sansSemiBold
                setTextColor(Theme.TEXT_PRIMARY)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
                gravity = Gravity.CENTER
                maxLines = 1
                setPadding(dpInt(2f), dpInt(8f), dpInt(2f), dpInt(8f))
                background = Theme.roundedDrawable(Theme.SCI_KEY, dp(10f), dpInt(1f), Theme.SCI_KEY_RIM)
                isClickable = true
                isFocusable = true
                setOnClickListener {
                    performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    close()
                    onSelectKey?.invoke(keyCode)
                }
            }
            addView(
                btn,
                LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
                    if (i < items.lastIndex) rightMargin = gap
                }
            )
        }
    }

    fun toggle() {
        if (isOpen) close() else open()
    }

    fun open() {
        if (isOpen) return
        isOpen = true
        visibility = VISIBLE
        animate().cancel()
        alpha = 0f
        translationY = dp(8f)
        animate()
            .alpha(1f)
            .translationY(0f)
            .setDuration(150L)
            .setInterpolator(DecelerateInterpolator())
            .start()
        onVisibilityChanged?.invoke(true)
    }

    fun close() {
        if (!isOpen) return
        isOpen = false
        onVisibilityChanged?.invoke(false)
        animate().cancel()
        animate()
            .alpha(0f)
            .translationY(dp(6f))
            .setDuration(110L)
            .withEndAction {
                if (!isOpen) visibility = GONE
            }
            .start()
    }
}

/**
 * Base animated modal bottom sheet overlay (backdrop + slide-up rounded panel).
 */
abstract class BaseBottomSheet(context: Context) : FrameLayout(context) {

    protected val density = context.resources.displayMetrics.density
    protected fun dp(v: Float): Float = v * density
    protected fun dpInt(v: Float): Int = (v * density).toInt()

    protected val backdrop: View
    protected val panel: LinearLayout
    protected var bottomInsetPx: Int = 0

    var isOpen: Boolean = false
        private set

    init {
        visibility = GONE
        isClickable = true
        isFocusable = true

        backdrop = View(context).apply {
            setBackgroundColor(Theme.BACKDROP)
            alpha = 0f
            setOnClickListener { close() }
        }
        addView(backdrop, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))

        panel = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            background = Theme.topRoundedDrawable(Theme.SHEET_BG, dp(24f), dpInt(1f), Theme.DISPLAY_RIM)
            isClickable = true
            isFocusable = true
            setPadding(dpInt(16f), dpInt(10f), dpInt(16f), dpInt(16f))
        }
        addView(
            panel,
            LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT, Gravity.BOTTOM)
        )

        val handle = View(context).apply {
            background = Theme.roundedDrawable(Theme.CARD_BORDER, dp(3f))
        }
        panel.addView(
            handle,
            LinearLayout.LayoutParams(dpInt(38f), dpInt(4.5f)).apply {
                gravity = Gravity.CENTER_HORIZONTAL
                bottomMargin = dpInt(10f)
            }
        )
    }

    fun applyBottomInset(insetPx: Int) {
        if (bottomInsetPx != insetPx) {
            bottomInsetPx = insetPx
            panel.setPadding(dpInt(16f), dpInt(10f), dpInt(16f), dpInt(16f) + insetPx)
            onBottomInsetChanged(insetPx)
        }
    }

    protected open fun onBottomInsetChanged(insetPx: Int) {}

    protected fun hideKeyboard() {
        val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
        imm?.hideSoftInputFromWindow(windowToken, 0)
        clearFocus()
    }

    open fun onOpened() {}
    open fun onClosed() {}

    fun open() {
        if (isOpen) return
        isOpen = true
        visibility = VISIBLE
        backdrop.animate().cancel()
        panel.animate().cancel()
        backdrop.alpha = 0f
        panel.translationY = dp(260f)
        backdrop.animate().alpha(1f).setDuration(190L).start()
        panel.animate()
            .translationY(0f)
            .setDuration(230L)
            .setInterpolator(DecelerateInterpolator(1.6f))
            .start()
        onOpened()
    }

    fun close() {
        if (!isOpen) return
        isOpen = false
        hideKeyboard()
        onClosed()
        backdrop.animate().cancel()
        panel.animate().cancel()
        backdrop.animate().alpha(0f).setDuration(150L).start()
        panel.animate()
            .translationY(dp(260f))
            .setDuration(170L)
            .withEndAction {
                if (!isOpen) {
                    visibility = GONE
                }
            }
            .start()
    }
}

/**
 * ScrollView that wraps content cleanly up to a dynamic max height, adapting automatically
 * whenever the soft keyboard (IME) opens or closes.
 */
private class MaxHeightScrollView(
    context: Context,
    initialMaxHeightPx: Int
) : ScrollView(context) {

    var maxHeightPx: Int = initialMaxHeightPx
        set(value) {
            if (field != value) {
                field = value.coerceAtLeast(1)
                requestLayout()
            }
        }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val cappedSpec = MeasureSpec.makeMeasureSpec(maxHeightPx, MeasureSpec.AT_MOST)
        super.onMeasure(widthMeasureSpec, cappedSpec)
    }
}

/**
 * Variables & Memory Sheet (`A–F, X, Y, M`):
 * Tap to insert, `Guardar` (STO) to store active result/solution/Ans,
 * `M+` / `M−` on `M`, and `Limpiar` on `X` (plus any defined variable).
 */
class VariablesSheetView(context: Context) : BaseBottomSheet(context) {

    var onInsertVar: ((String) -> Unit)? = null
    var onStoreVar: ((String) -> Unit)? = null
    var onClearVar: ((String) -> Unit)? = null
    var onMemOp: ((String) -> Unit)? = null

    private val listContainer: LinearLayout
    private val preferredOrder = listOf("X", "Y", "M", "A", "B", "C", "D", "E", "F")

    init {
        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val title = TextView(context).apply {
            text = "Variables y memoria"
            typeface = AppFonts.sansBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 18.5f)
        }
        val closeBtn = VectorIconButton(context, VectorIconButton.IconKind.CLOSE, Theme.TEXT_SECONDARY).apply {
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                close()
            }
        }
        header.addView(title, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        header.addView(closeBtn, LinearLayout.LayoutParams(dpInt(32f), dpInt(32f)))
        panel.addView(header, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(6f)
        })

        val subtitle = TextView(context).apply {
            text = "Toca una variable para insertarla · Guardar almacena el resultado o Ans"
            typeface = AppFonts.sansRegular
            setTextColor(Theme.TEXT_MUTED)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
        }
        panel.addView(subtitle, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(12f)
        })

        listContainer = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
        }
        val scroll = ScrollView(context).apply {
            isVerticalScrollBarEnabled = true
            overScrollMode = OVER_SCROLL_NEVER
            addView(listContainer, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }
        val maxH = (context.resources.displayMetrics.heightPixels * 0.62f).toInt()
        panel.addView(scroll, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, maxH))
    }

    fun updateVariables(variables: List<VariableItem>) {
        listContainer.removeAllViews()
        val byName = variables.associateBy { it.name }
        val ordered = preferredOrder.map { name ->
            byName[name] ?: VariableItem(name = name, hasValue = false, displayText = "0", isUserDefined = false)
        }

        for (i in ordered.indices) {
            val item = ordered[i]
            listContainer.addView(
                createVarCard(item),
                LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                    if (i < ordered.lastIndex) bottomMargin = dpInt(8f)
                }
            )
        }
    }

    private fun createVarCard(item: VariableItem): View {
        val isX = item.name == "X"
        val isM = item.name == "M"

        val card = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dpInt(12f), dpInt(10f), dpInt(12f), dpInt(10f))
            background = Theme.roundedDrawable(
                fillColor = Theme.CARD_ELEVATED,
                radiusPx = dp(13f),
                strokeWidthPx = dpInt(1f),
                strokeColor = if (isX && !item.isUserDefined) Theme.ACCENT_PURPLE_BORDER else Theme.CARD_BORDER
            )
            isClickable = true
            isFocusable = true
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                onInsertVar?.invoke(item.name)
                close()
            }
        }

        val topRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }

        val badge = TextView(context).apply {
            text = if (isX) "x" else item.name
            typeface = if (isX) AppFonts.monoItalic else AppFonts.monoBold
            setTextColor(if (isX) Theme.X_KEY_TEXT else Theme.ACCENT_PURPLE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15.5f)
            gravity = Gravity.CENTER
            minWidth = dpInt(34f)
            minHeight = dpInt(34f)
            background = Theme.roundedDrawable(
                fillColor = if (isX) Theme.X_KEY_BG else Theme.ACCENT_PURPLE_SOFT,
                radiusPx = dp(9f),
                strokeWidthPx = dpInt(1f),
                strokeColor = if (isX) Theme.X_KEY_RIM else Theme.ACCENT_PURPLE_BORDER
            )
        }

        val valCol = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
        }
        val valueText = when {
            isX && !item.isUserDefined -> "Vacía (incógnita)"
            !item.hasValue && !item.isUserDefined -> "0"
            else -> item.displayText
        }
        val valueTv = TextView(context).apply {
            text = valueText
            typeface = if (isX && !item.isUserDefined) AppFonts.sansMedium else AppFonts.monoMedium
            setTextColor(if (isX && !item.isUserDefined) Theme.TEXT_MUTED else Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        valCol.addView(valueTv)

        if (isX) {
            val caption = TextView(context).apply {
                text = "Si está vacía, x actúa como incógnita al resolver"
                typeface = AppFonts.sansRegular
                setTextColor(Theme.TEXT_MUTED)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f)
            }
            valCol.addView(caption, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                topMargin = dpInt(2f)
            })
        }

        val actions = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }

        if (isM) {
            actions.addView(
                makeActionChip("M+", Theme.ACCENT_PURPLE, Theme.ACCENT_PURPLE_SOFT, Theme.ACCENT_PURPLE_BORDER) {
                    onMemOp?.invoke("add")
                },
                LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                    rightMargin = dpInt(5f)
                }
            )
            actions.addView(
                makeActionChip("M−", Theme.ACCENT_PURPLE, Theme.ACCENT_PURPLE_SOFT, Theme.ACCENT_PURPLE_BORDER) {
                    onMemOp?.invoke("sub")
                },
                LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                    rightMargin = dpInt(5f)
                }
            )
        }

        if ((isX && (item.isUserDefined || item.hasValue)) || (!isX && item.hasValue)) {
            actions.addView(
                makeActionChip("Limpiar", Theme.ACTION_TEXT, Theme.ACTION_KEY, Theme.ACTION_KEY_RIM) {
                    onClearVar?.invoke(item.name)
                },
                LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                    rightMargin = dpInt(5f)
                }
            )
        }

        actions.addView(
            makeActionChip("Guardar", Theme.TEXT_PRIMARY, Theme.OP_KEY, Theme.OP_KEY_RIM) {
                onStoreVar?.invoke(item.name)
            }
        )

        topRow.addView(badge, LinearLayout.LayoutParams(dpInt(34f), dpInt(34f)).apply {
            rightMargin = dpInt(10f)
        })
        topRow.addView(valCol, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dpInt(8f)
        })
        topRow.addView(actions, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))

        card.addView(topRow)
        return card
    }

    private fun makeActionChip(label: String, textColor: Int, bgColor: Int, borderColor: Int, onClick: () -> Unit): TextView =
        TextView(context).apply {
            text = label
            typeface = AppFonts.sansSemiBold
            setTextColor(textColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            setPadding(dpInt(9f), dpInt(5.5f), dpInt(9f), dpInt(5.5f))
            background = Theme.roundedDrawable(bgColor, dp(8f), dpInt(1f), borderColor)
            isClickable = true
            isFocusable = true
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                onClick()
            }
        }
}

/**
 * Searchable 40 Physical Constants Sheet (`Constantes físicas`):
 * Real-time Spanish accent-insensitive search by name, symbol, SI unit, or index.
 * 1 tap inserts the constant directly into the active formula.
 */
class ConstantsSheetView(context: Context) : BaseBottomSheet(context) {

    data class PhysicalConstantEntry(
        val number: Int,
        val symbol: String,
        val asciiAlias: String,
        val spanishName: String,
        val valueAndUnits: String
    )

    var onSelectConstant: ((Int) -> Unit)? = null

    private val searchEdit: EditText
    private val clearSearchBtn: TextView
    private val countPill: TextView
    private val listContainer: LinearLayout
    private val scrollView: MaxHeightScrollView

    private val allConstants = listOf(
        PhysicalConstantEntry(1,  "mₚ",  "mp",  "Masa del protón",                       "1.672621637×10⁻²⁷ kg"),
        PhysicalConstantEntry(2,  "mₙ",  "mn",  "Masa del neutrón",                      "1.674927211×10⁻²⁷ kg"),
        PhysicalConstantEntry(3,  "mₑ",  "me",  "Masa del electrón",                     "9.10938215×10⁻³¹ kg"),
        PhysicalConstantEntry(4,  "mμ",  "mmu", "Masa del muón",                         "1.8835313×10⁻²⁸ kg"),
        PhysicalConstantEntry(5,  "a₀",  "a0",  "Radio de Bohr",                         "5.291772086×10⁻¹¹ m"),
        PhysicalConstantEntry(6,  "h",   "h",   "Constante de Planck",                   "6.62606896×10⁻³⁴ J·s"),
        PhysicalConstantEntry(7,  "μN",  "mun", "Magnetón nuclear",                      "5.05078324×10⁻²⁷ J/T"),
        PhysicalConstantEntry(8,  "μB",  "mub", "Magnetón de Bohr",                      "9.27400915×10⁻²⁴ J/T"),
        PhysicalConstantEntry(9,  "ħ",   "hbar","Constante de Dirac (Planck reducida)",  "1.054571628×10⁻³⁴ J·s"),
        PhysicalConstantEntry(10, "α",   "alpha","Constante de estructura fina",         "7.297352538×10⁻³"),
        PhysicalConstantEntry(11, "rₑ",  "re",  "Radio clásico del electrón",            "2.817940289×10⁻¹⁵ m"),
        PhysicalConstantEntry(12, "λc",  "lc",  "Longitud de onda Compton",              "2.426310218×10⁻¹² m"),
        PhysicalConstantEntry(13, "γₚ",  "gp",  "Relación giromagnética del protón",     "2.675222099×10⁸ s⁻¹·T⁻¹"),
        PhysicalConstantEntry(14, "λcp", "lcp", "Longitud de onda Compton del protón",   "1.321409845×10⁻¹⁵ m"),
        PhysicalConstantEntry(15, "λcn", "lcn", "Longitud de onda Compton del neutrón",  "1.319590895×10⁻¹⁵ m"),
        PhysicalConstantEntry(16, "R∞",  "rinf","Constante de Rydberg",                  "1.097373157×10⁷ m⁻¹"),
        PhysicalConstantEntry(17, "u",   "u",   "Unidad de masa atómica unificada",      "1.660538782×10⁻²⁷ kg"),
        PhysicalConstantEntry(18, "μₚ",  "mup", "Momento magnético del protón",         "1.410606662×10⁻²⁶ J/T"),
        PhysicalConstantEntry(19, "μₑ",  "mue", "Momento magnético del electrón",       "−9.28476377×10⁻²⁴ J/T"),
        PhysicalConstantEntry(20, "μₙ",  "mun", "Momento magnético del neutrón",        "−9.6623641×10⁻²⁷ J/T"),
        PhysicalConstantEntry(21, "μμ",  "mumu","Momento magnético del muón",           "−4.49044786×10⁻²⁶ J/T"),
        PhysicalConstantEntry(22, "F",   "f",   "Constante de Faraday",                  "96 485.3399 C/mol"),
        PhysicalConstantEntry(23, "e",   "e",   "Carga elemental",                       "1.602176487×10⁻¹⁹ C"),
        PhysicalConstantEntry(24, "Nₐ",  "na",  "Número de Avogadro",                    "6.02214179×10²³ mol⁻¹"),
        PhysicalConstantEntry(25, "k",   "k",   "Constante de Boltzmann",                "1.3806504×10⁻²³ J/K"),
        PhysicalConstantEntry(26, "Vₘ",  "vm",  "Volumen molar de gas ideal",            "0.022413996 m³/mol"),
        PhysicalConstantEntry(27, "R",   "r",   "Constante universal de los gases",      "8.314472 J/(mol·K)"),
        PhysicalConstantEntry(28, "c₀",  "c0",  "Velocidad de la luz en el vacío",       "299 792 458 m/s"),
        PhysicalConstantEntry(29, "c₁",  "c1",  "Primera constante de radiación",        "3.74177118×10⁻¹⁶ W·m²"),
        PhysicalConstantEntry(30, "c₂",  "c2",  "Segunda constante de radiación",        "0.014387752 m·K"),
        PhysicalConstantEntry(31, "σ",   "sigma","Constante de Stefan-Boltzmann",        "5.6704×10⁻⁸ W/(m²·K⁴)"),
        PhysicalConstantEntry(32, "ε₀",  "e0",  "Permitividad eléctrica del vacío",      "8.854187817×10⁻¹² F/m"),
        PhysicalConstantEntry(33, "μ₀",  "mu0", "Permeabilidad magnética del vacío",     "1.256637061×10⁻⁶ N/A²"),
        PhysicalConstantEntry(34, "Φ₀",  "phi0","Cuanto de flujo magnético",             "2.067833667×10⁻¹⁵ Wb"),
        PhysicalConstantEntry(35, "g",   "g",   "Gravedad estándar",                     "9.80665 m/s²"),
        PhysicalConstantEntry(36, "G₀",  "g0",  "Cuanto de conductancia",                "7.7480917×10⁻⁵ S"),
        PhysicalConstantEntry(37, "Z₀",  "z0",  "Impedancia característica del vacío",   "376.7303134 Ω"),
        PhysicalConstantEntry(38, "t",   "t",   "Cero de la escala Celsius",             "273.15 K"),
        PhysicalConstantEntry(39, "G",   "g",   "Constante de gravitación universal",    "6.67428×10⁻¹¹ m³/(kg·s²)"),
        PhysicalConstantEntry(40, "atm", "atm", "Atmósfera estándar",                    "101 325 Pa")
    )

    private val searchIndex = allConstants.map { entry ->
        normalizeQuery("${entry.number} ${entry.symbol} ${entry.asciiAlias} ${entry.spanishName} ${entry.valueAndUnits}")
    }

    init {
        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val title = TextView(context).apply {
            text = "Constantes físicas"
            typeface = AppFonts.sansBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 18.5f)
        }
        countPill = TextView(context).apply {
            text = "40"
            typeface = AppFonts.sansBold
            setTextColor(Theme.ACCENT_PURPLE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
            setPadding(dpInt(8f), dpInt(3f), dpInt(8f), dpInt(3f))
            background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(8f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
        }
        val closeBtn = VectorIconButton(context, VectorIconButton.IconKind.CLOSE, Theme.TEXT_SECONDARY).apply {
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                close()
            }
        }
        header.addView(title, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        header.addView(countPill, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
            rightMargin = dpInt(8f)
        })
        header.addView(closeBtn, LinearLayout.LayoutParams(dpInt(32f), dpInt(32f)))
        panel.addView(header, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(10f)
        })

        // Search Bar
        val searchBox = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dpInt(12f), dpInt(2f), dpInt(8f), dpInt(2f))
            background = Theme.roundedDrawable(Theme.INPUT_BG, dp(12f), dpInt(1f), Theme.INPUT_BORDER)
        }

        searchEdit = EditText(context).apply {
            hint = "Buscar constante (ej. gravedad, luz, Planck)..."
            setHintTextColor(Theme.TEXT_MUTED)
            setTextColor(Theme.TEXT_PRIMARY)
            typeface = AppFonts.sansRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
            isSingleLine = true
            background = null
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            imeOptions = EditorInfo.IME_ACTION_SEARCH
            setPadding(0, dpInt(9f), dpInt(6f), dpInt(9f))
            setOnFocusChangeListener { _, hasFocus ->
                searchBox.background = Theme.roundedDrawable(
                    fillColor = Theme.INPUT_BG,
                    radiusPx = dp(12f),
                    strokeWidthPx = dpInt(if (hasFocus) 1.3f else 1f),
                    strokeColor = if (hasFocus) Theme.INPUT_BORDER_FOCUSED else Theme.INPUT_BORDER
                )
            }
        }

        clearSearchBtn = TextView(context).apply {
            text = "×"
            typeface = AppFonts.sansBold
            setTextColor(Theme.TEXT_SECONDARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
            gravity = Gravity.CENTER
            setPadding(dpInt(8f), dpInt(4f), dpInt(8f), dpInt(4f))
            visibility = GONE
            isClickable = true
            isFocusable = true
            setOnClickListener {
                searchEdit.setText("")
            }
        }

        searchEdit.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) = Unit
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) = Unit
            override fun afterTextChanged(s: Editable?) {
                val query = s?.toString() ?: ""
                clearSearchBtn.visibility = if (query.isNotEmpty()) VISIBLE else GONE
                renderFiltered(query)
            }
        })

        searchBox.addView(searchEdit, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        searchBox.addView(clearSearchBtn, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        panel.addView(searchBox, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(10f)
        })

        listContainer = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
        }
        val screenH = context.resources.displayMetrics.heightPixels
        scrollView = MaxHeightScrollView(context, (screenH * 0.56f).toInt()).apply {
            isVerticalScrollBarEnabled = true
            overScrollMode = OVER_SCROLL_NEVER
            addView(listContainer, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }
        panel.addView(scrollView, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))

        renderFiltered("")
    }

    override fun onBottomInsetChanged(insetPx: Int) {
        val screenH = context.resources.displayMetrics.heightPixels
        val avail = (screenH - insetPx - dpInt(170f)).coerceAtLeast(dpInt(140f))
        scrollView.maxHeightPx = minOf((screenH * 0.56f).toInt(), avail)
    }

    override fun onOpened() {
        if (searchEdit.text.isNotEmpty()) {
            searchEdit.setText("")
        }
        scrollView.scrollTo(0, 0)
    }

    private fun normalizeQuery(raw: String): String {
        val decomposed = Normalizer.normalize(raw.lowercase(Locale.ROOT), Normalizer.Form.NFD)
        val sb = StringBuilder(decomposed.length)
        for (ch in decomposed) {
            if (Character.getType(ch) != Character.NON_SPACING_MARK.toInt()) {
                sb.append(ch)
            }
        }
        return sb.toString()
    }

    private fun renderFiltered(query: String) {
        val normalized = normalizeQuery(query.trim())
        val tokens = if (normalized.isEmpty()) emptyList() else normalized.split(' ').filter { it.isNotEmpty() }

        listContainer.removeAllViews()
        var matches = 0
        for (i in allConstants.indices) {
            val hay = searchIndex[i]
            if (tokens.isEmpty() || tokens.all { hay.contains(it) }) {
                val entry = allConstants[i]
                matches++
                listContainer.addView(
                    createConstantCard(entry),
                    LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                        bottomMargin = dpInt(7f)
                    }
                )
            }
        }

        countPill.text = matches.toString()
        if (matches == 0) {
            val empty = TextView(context).apply {
                text = "No se encontraron constantes para «$query»."
                typeface = AppFonts.sansRegular
                setTextColor(Theme.TEXT_MUTED)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
                gravity = Gravity.CENTER
                setPadding(0, dpInt(28f), 0, dpInt(28f))
            }
            listContainer.addView(empty, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }
        scrollView.scrollTo(0, 0)
    }

    private fun createConstantCard(entry: PhysicalConstantEntry): View {
        val card = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dpInt(11f), dpInt(9f), dpInt(11f), dpInt(9f))
            background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(12f), dpInt(1f), Theme.CARD_BORDER)
            isClickable = true
            isFocusable = true
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                onSelectConstant?.invoke(entry.number)
                close()
            }
        }

        val symBadge = TextView(context).apply {
            text = entry.symbol
            typeface = if (entry.symbol == "atm") AppFonts.monoBold else AppFonts.monoItalic
            setTextColor(Theme.MATH_CONST)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, if (entry.symbol.length >= 3) 12.5f else 15f)
            gravity = Gravity.CENTER
            background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(9f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
        }

        val textCol = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
        }
        val nameTv = TextView(context).apply {
            text = entry.spanishName
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        val valueTv = TextView(context).apply {
            text = entry.valueAndUnits
            typeface = AppFonts.monoRegular
            setTextColor(Theme.TEXT_SECONDARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        textCol.addView(nameTv)
        textCol.addView(valueTv, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            topMargin = dpInt(2f)
        })

        card.addView(symBadge, LinearLayout.LayoutParams(dpInt(44f), dpInt(36f)).apply {
            rightMargin = dpInt(11f)
        })
        card.addView(textCol, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        return card
    }
}

/**
 * Visual History bottom sheet rendering both numeric calculations and solved equations natively in 2D math.
 */
class HistorySheetView(context: Context) : BaseBottomSheet(context) {

    var onSelectHistory: ((index: Int) -> Unit)? = null
    var onCopyText: ((String) -> Unit)? = null
    var onLongPressCopy: ((plain: String, latex: String, typst: String) -> Unit)? = null
    var onClearHistory: (() -> Unit)? = null

    private val listContainer: LinearLayout
    private val emptyLabel: TextView
    private val clearBtn: TextView

    init {
        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }

        val title = TextView(context).apply {
            text = "Historial"
            typeface = AppFonts.sansBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 19f)
        }

        clearBtn = TextView(context).apply {
            text = "Limpiar"
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.ACTION_TEXT)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            setPadding(dpInt(12f), dpInt(6f), dpInt(12f), dpInt(6f))
            background = Theme.roundedDrawable(Theme.ACTION_KEY, dp(10f))
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                onClearHistory?.invoke()
            }
        }

        val closeBtn = VectorIconButton(context, VectorIconButton.IconKind.CLOSE, Theme.TEXT_SECONDARY).apply {
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                close()
            }
        }

        header.addView(title, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        header.addView(clearBtn, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
            rightMargin = dpInt(8f)
        })
        header.addView(closeBtn, LinearLayout.LayoutParams(dpInt(32f), dpInt(32f)))

        panel.addView(header, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(14f)
        })

        emptyLabel = TextView(context).apply {
            text = "Aún no hay cálculos guardados."
            typeface = AppFonts.sansRegular
            setTextColor(Theme.TEXT_MUTED)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            gravity = Gravity.CENTER
            setPadding(0, dpInt(36f), 0, dpInt(36f))
        }

        listContainer = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
        }

        val scroll = ScrollView(context).apply {
            isVerticalScrollBarEnabled = true
            overScrollMode = OVER_SCROLL_NEVER
            addView(listContainer, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }

        val maxH = (context.resources.displayMetrics.heightPixels * 0.62f).toInt()
        panel.addView(emptyLabel, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        panel.addView(scroll, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, maxH))
    }

    fun updateHistory(items: List<HistoryItem>) {
        listContainer.removeAllViews()
        val hasItems = items.isNotEmpty()
        emptyLabel.visibility = if (hasItems) GONE else VISIBLE
        clearBtn.visibility = if (hasItems) VISIBLE else GONE

        for (i in items.indices.reversed()) {
            val item = items[i]
            val card = createHistoryCard(item)
            listContainer.addView(card, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = dpInt(10f)
            })
        }
    }

    private fun createHistoryCard(item: HistoryItem): View {
        val isEq = item.isEquation || item.solutions.isNotEmpty() || item.solutionNote.isNotEmpty()

        val card = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            background = Theme.roundedDrawable(
                fillColor = Theme.CARD_ELEVATED,
                radiusPx = dp(14f),
                strokeWidthPx = dpInt(1f),
                strokeColor = if (isEq) Theme.ACCENT_PURPLE_BORDER else Theme.CARD_BORDER
            )
            setPadding(dpInt(14f), dpInt(11f), dpInt(14f), dpInt(11f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                onSelectHistory?.invoke(item.index)
                close()
            }
        }

        if (isEq) {
            val badgeRow = LinearLayout(context).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            val eqTag = TextView(context).apply {
                text = "Ecuación"
                typeface = AppFonts.sansBold
                setTextColor(Theme.ACCENT_PURPLE)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 10f)
                setPadding(dpInt(7f), dpInt(2.5f), dpInt(7f), dpInt(2.5f))
                background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(7f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
            }
            badgeRow.addView(eqTag)

            if (item.solutionNote.isNotEmpty()) {
                val isComplex = item.solutions.any { it.isComplex } || item.solutionNote.contains("complej", ignoreCase = true)
                val noteTag = TextView(context).apply {
                    text = item.solutionNote
                    typeface = AppFonts.sansSemiBold
                    setTextColor(if (isComplex) Theme.CMPLX_CYAN else Theme.TEXT_SECONDARY)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 10f)
                    setPadding(dpInt(7f), dpInt(2.5f), dpInt(7f), dpInt(2.5f))
                    background = Theme.roundedDrawable(
                        fillColor = if (isComplex) Theme.CMPLX_BG else Theme.PILL_IDLE_BG,
                        radiusPx = dp(7f),
                        strokeWidthPx = dpInt(1f),
                        strokeColor = if (isComplex) Theme.CMPLX_BORDER else Theme.PILL_IDLE_BORDER
                    )
                }
                badgeRow.addView(noteTag, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                    leftMargin = dpInt(6f)
                })
            }
            card.addView(badgeRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = dpInt(6f)
            })
        }

        val exprView = MiniMathView(context, textSizeSp = 15.5f, textColor = Theme.TEXT_SECONDARY, rightAlign = false).apply {
            setSlot(item.inputSlot)
        }
        card.addView(exprView, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(6f)
        })

        if (item.solutions.isNotEmpty()) {
            val solsBox = LinearLayout(context).apply {
                orientation = LinearLayout.VERTICAL
            }
            for (sIdx in item.solutions.indices) {
                val sol = item.solutions[sIdx]
                val solRow = LinearLayout(context).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                }
                val lbl = TextView(context).apply {
                    text = "${sol.label} ="
                    typeface = AppFonts.monoBold
                    setTextColor(if (sol.isComplex) Theme.CMPLX_CYAN else Theme.ACCENT_PURPLE)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                    setPadding(0, 0, dpInt(8f), 0)
                }
                val slotToShow = if (sol.exactSlot.nodes.isNotEmpty()) sol.exactSlot else sol.decimalSlot
                val mv = MiniMathView(context, textSizeSp = 16.5f, textColor = Theme.TEXT_RESULT, rightAlign = false).apply {
                    setSlot(slotToShow)
                }
                solRow.addView(lbl, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
                solRow.addView(mv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
                solsBox.addView(solRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                    if (sIdx < item.solutions.lastIndex) bottomMargin = dpInt(3f)
                })
            }

            val bottomRow = LinearLayout(context).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            if (item.outputCopyText.isNotEmpty()) {
                bottomRow.addView(makeCopyChip(item), LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                    rightMargin = dpInt(10f)
                })
            }
            bottomRow.addView(solsBox, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
            card.addView(bottomRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        } else {
            val bottomRow = LinearLayout(context).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            if (item.outputCopyText.isNotEmpty()) {
                bottomRow.addView(makeCopyChip(item), LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                    rightMargin = dpInt(10f)
                })
            }
            if (item.outputSlot.nodes.isNotEmpty()) {
                val resultView = MiniMathView(context, textSizeSp = 18f, textColor = Theme.TEXT_RESULT, rightAlign = true).apply {
                    setSlot(item.outputSlot)
                }
                bottomRow.addView(resultView, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
            } else if (item.solutionNote.isNotEmpty()) {
                val noteTv = TextView(context).apply {
                    text = item.solutionNote
                    typeface = AppFonts.sansMedium
                    setTextColor(Theme.TEXT_SECONDARY)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
                    gravity = Gravity.END
                }
                bottomRow.addView(noteTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
            }
            card.addView(bottomRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }

        return card
    }

    private fun makeCopyChip(item: HistoryItem): TextView = TextView(context).apply {
        val plain = item.outputCopyText
        val latex = item.outputCopyLatex.ifEmpty { plain }
        val typst = item.outputCopyTypst.ifEmpty { plain }
        text = "Copiar"
        typeface = AppFonts.sansSemiBold
        setTextColor(Theme.ACCENT_PURPLE)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
        setPadding(dpInt(10f), dpInt(5f), dpInt(10f), dpInt(5f))
        background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(8f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
        isClickable = true
        isLongClickable = true
        setOnClickListener {
            performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
            onCopyText?.invoke(plain)
        }
        setOnLongClickListener {
            performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            onLongPressCopy?.invoke(plain, latex, typst)
            true
        }
    }
}

/**
 * Spanish Settings bottom sheet (Ajustes) for CalculaR v3.1.1:
 * Decimal separator, Prefer decimals toggle, Angle mode, Calculation mode,
 * clear Rounding modes (Automático / Científico / Fijo 0–9) with dynamic examples,
 * Tutorial replay row, and About CalculaR v3.1.1.
 */
class SettingsSheetView(context: Context) : BaseBottomSheet(context) {

    var onDecimalSeparatorChanged: ((String) -> Unit)? = null
    var onPreferDecimalsChanged: ((Boolean) -> Unit)? = null
    var onAngleModeChanged: ((String) -> Unit)? = null
    var onCalcModeChanged: ((String) -> Unit)? = null
    var onRoundingModeChanged: ((String) -> Unit)? = null
    var onReplayTutorial: (() -> Unit)? = null
    var onOpenUrl: ((String) -> Unit)? = null

    private val dotPill: TextView
    private val commaPill: TextView
    private val preferDecimalsSwitch: PurpleToggleSwitch

    private val degPill: TextView
    private val radPill: TextView
    private val graPill: TextView

    private val compPill: TextView
    private val cmplxPill: TextView

    private val autoPill: TextView
    private val sciPill: TextView
    private val fixPill: TextView
    private val roundingDescText: TextView
    private val fixDigitsRow: LinearLayout
    private val fixDigitPills = ArrayList<TextView>(10)

    private var currentIndicators = Indicators()

    init {
        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val title = TextView(context).apply {
            text = "Ajustes"
            typeface = AppFonts.sansBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 19f)
        }
        val closeBtn = VectorIconButton(context, VectorIconButton.IconKind.CLOSE, Theme.TEXT_SECONDARY).apply {
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                close()
            }
        }
        header.addView(title, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        header.addView(closeBtn, LinearLayout.LayoutParams(dpInt(32f), dpInt(32f)))
        panel.addView(header, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(12f)
        })

        val body = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
        }

        // 1. Decimal Separator
        body.addView(makeSectionLabel("Separador decimal"))
        val decRow = makePillRow()
        dotPill = makeSegmentPill("Punto (3.14)") { onDecimalSeparatorChanged?.invoke(".") }
        commaPill = makeSegmentPill("Coma (3,14)") { onDecimalSeparatorChanged?.invoke(",") }
        decRow.addView(dotPill, segmentParams(marginEnd = dpInt(8f)))
        decRow.addView(commaPill, segmentParams())
        body.addView(decRow, rowParams())

        // 2. Prefer Decimals toggle
        preferDecimalsSwitch = PurpleToggleSwitch(context).apply {
            onCheckedChange = { checked -> onPreferDecimalsChanged?.invoke(checked) }
        }
        body.addView(
            makeToggleRow(
                "Preferir números decimales",
                "Mostrar decimales por defecto antes que fracciones y radicales",
                preferDecimalsSwitch
            ),
            rowParams()
        )

        // 3. Quick Angle Mode pills
        body.addView(makeSectionLabel("Unidad de ángulo"))
        val angleRow = makePillRow()
        degPill = makeSegmentPill("Deg") { onAngleModeChanged?.invoke("Deg") }
        radPill = makeSegmentPill("Rad") { onAngleModeChanged?.invoke("Rad") }
        graPill = makeSegmentPill("Gra") { onAngleModeChanged?.invoke("Gra") }
        angleRow.addView(degPill, segmentParams(marginEnd = dpInt(6f)))
        angleRow.addView(radPill, segmentParams(marginEnd = dpInt(6f)))
        angleRow.addView(graPill, segmentParams())
        body.addView(angleRow, rowParams())

        // 4. Quick Calculation Mode pills
        body.addView(makeSectionLabel("Modo de cálculo"))
        val modeRow = makePillRow()
        compPill = makeSegmentPill("COMP (Real)") { onCalcModeChanged?.invoke("COMP") }
        cmplxPill = makeSegmentPill("CMPLX (Complejos)") { onCalcModeChanged?.invoke("CMPLX") }
        modeRow.addView(compPill, segmentParams(marginEnd = dpInt(8f)))
        modeRow.addView(cmplxPill, segmentParams())
        body.addView(modeRow, rowParams())

        // 5. Clear Spanish Rounding Mode pills + dynamic explanation & example
        body.addView(makeSectionLabel("Redondeo y formato numérico"))
        val roundRow = makePillRow()
        autoPill = makeSegmentPill("Automático") { onRoundingModeChanged?.invoke("Norm_2") }
        sciPill = makeSegmentPill("Científico") { onRoundingModeChanged?.invoke("Norm_1") }
        fixPill = makeSegmentPill("Fijo") {
            val target = if (currentIndicators.isFix) currentIndicators.roundingMode else "Fix_2"
            onRoundingModeChanged?.invoke(target)
        }
        roundRow.addView(autoPill, segmentParams(marginEnd = dpInt(6f)))
        roundRow.addView(sciPill, segmentParams(marginEnd = dpInt(6f)))
        roundRow.addView(fixPill, segmentParams())
        body.addView(roundRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(6f)
        })

        roundingDescText = TextView(context).apply {
            typeface = AppFonts.sansRegular
            setTextColor(Theme.TEXT_SECONDARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.8f)
            setLineSpacing(dp(1.5f), 1f)
            setPadding(dpInt(11f), dpInt(8f), dpInt(11f), dpInt(8f))
            background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(10f), dpInt(1f), Theme.CARD_BORDER)
        }
        body.addView(roundingDescText, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(8f)
        })

        // Fix digits sub-strip (visible when Fijo mode is active)
        fixDigitsRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            visibility = GONE
        }
        for (d in 0..9) {
            val digitPill = makeSegmentPill(d.toString(), compact = true) {
                onRoundingModeChanged?.invoke("Fix_$d")
            }
            fixDigitPills.add(digitPill)
            fixDigitsRow.addView(digitPill, segmentParams(marginEnd = if (d < 9) dpInt(3f) else 0))
        }
        body.addView(fixDigitsRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(12f)
        })

        // 6. Replay interactive gesture tutorial row
        body.addView(buildTutorialRow(), LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(10f)
        })

        // 7. About CalculaR v3.1.1 card
        body.addView(buildAboutCard(), LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            topMargin = dpInt(2f)
            bottomMargin = dpInt(6f)
        })

        val scroll = ScrollView(context).apply {
            isVerticalScrollBarEnabled = false
            overScrollMode = OVER_SCROLL_NEVER
            addView(body, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }
        val maxH = (context.resources.displayMetrics.heightPixels * 0.72f).toInt()
        panel.addView(scroll, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, maxH))
    }

    fun updateIndicators(ind: Indicators) {
        currentIndicators = ind
        stylePill(dotPill, ind.decimalSeparator == ".")
        stylePill(commaPill, ind.decimalSeparator == ",")
        preferDecimalsSwitch.setChecked(ind.preferDecimals, animate = false)

        stylePill(degPill, ind.angleMode == "Deg")
        stylePill(radPill, ind.angleMode == "Rad")
        stylePill(graPill, ind.angleMode == "Gra")

        stylePill(compPill, !ind.cmplx)
        stylePill(cmplxPill, ind.cmplx, accentColor = Theme.CMPLX_CYAN, activeBg = Theme.CMPLX_BG, activeBorder = Theme.CMPLX_BORDER)

        val isFix = ind.isFix
        val sep = ind.decimalSeparator
        stylePill(autoPill, ind.roundingMode == "Norm_2")
        stylePill(sciPill, ind.roundingMode == "Norm_1")
        val fixDigits = if (isFix) ind.roundingMode.removePrefix("Fix_").toIntOrNull() ?: 2 else -1
        fixPill.text = if (isFix) "Fijo $fixDigits" else "Fijo"
        stylePill(fixPill, isFix)

        roundingDescText.text = when {
            ind.roundingMode == "Norm_2" ->
                "Automático (Norm 2): muestra decimales normales hasta 10⁻⁹ y solo usa ×10ⁿ en números extremos.\nEj: 0${sep}005 → 0${sep}005"
            ind.roundingMode == "Norm_1" ->
                "Científico pronto (Norm 1): pasa a notación científica cuando el número es menor que 0${sep}01.\nEj: 0${sep}005 → 5×10⁻³"
            else -> {
                val samplePi = String.format(Locale.US, "%.${fixDigits.coerceIn(0, 9)}f", Math.PI).replace(".", sep)
                "Decimales fijos (Fix $fixDigits): redondea siempre a $fixDigits decimales.\nEj: π → $samplePi"
            }
        }

        fixDigitsRow.visibility = if (isFix) VISIBLE else GONE
        if (isFix) {
            for (d in 0..9) {
                stylePill(fixDigitPills[d], d == fixDigits)
            }
        }
    }

    private fun buildTutorialRow(): View {
        val row = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(13f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
            setPadding(dpInt(13f), dpInt(11f), dpInt(13f), dpInt(11f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                close()
                onReplayTutorial?.invoke()
            }
        }

        val textCol = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
        val titleTv = TextView(context).apply {
            text = "Tutorial interactivo de gestos"
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
        }
        val subTv = TextView(context).apply {
            text = "Repetir la guía de deslizar hacia arriba, cursor 2D, sistemas y LaTeX/Typst"
            typeface = AppFonts.sansRegular
            setTextColor(Theme.TEXT_MUTED)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.2f)
        }
        textCol.addView(titleTv)
        textCol.addView(subTv, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            topMargin = dpInt(2f)
        })

        val badge = TextView(context).apply {
            text = "Ver"
            typeface = AppFonts.sansBold
            setTextColor(Theme.ACCENT_PURPLE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            setPadding(dpInt(12f), dpInt(6f), dpInt(12f), dpInt(6f))
            background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(9f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
        }

        row.addView(textCol, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dpInt(12f)
        })
        row.addView(badge, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        return row
    }

    private fun makeSectionLabel(text: String): TextView = TextView(context).apply {
        this.text = text
        typeface = AppFonts.sansSemiBold
        setTextColor(Theme.TEXT_SECONDARY)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
        setPadding(dpInt(2f), dpInt(2f), 0, dpInt(6f))
    }

    private fun makePillRow(): LinearLayout = LinearLayout(context).apply {
        orientation = LinearLayout.HORIZONTAL
    }

    private fun makeSegmentPill(label: String, compact: Boolean = false, onClick: () -> Unit): TextView =
        TextView(context).apply {
            text = label
            typeface = AppFonts.sansSemiBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, if (compact) 11.5f else 12.5f)
            gravity = Gravity.CENTER
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            setPadding(dpInt(if (compact) 2f else 6f), dpInt(if (compact) 6f else 9f), dpInt(if (compact) 2f else 6f), dpInt(if (compact) 6f else 9f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                onClick()
            }
        }

    private fun stylePill(
        view: TextView,
        active: Boolean,
        accentColor: Int = Theme.ACCENT_PURPLE,
        activeBg: Int = Theme.ACCENT_PURPLE_SOFT,
        activeBorder: Int = Theme.ACCENT_PURPLE_BORDER
    ) {
        view.setTextColor(if (active) accentColor else Theme.TEXT_SECONDARY)
        view.background = Theme.roundedDrawable(
            fillColor = if (active) activeBg else Theme.CARD_ELEVATED,
            radiusPx = dp(10f),
            strokeWidthPx = dpInt(1f),
            strokeColor = if (active) activeBorder else Theme.CARD_BORDER
        )
    }

    private fun makeToggleRow(title: String, subtitle: String, toggle: PurpleToggleSwitch): View {
        val row = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(13f), dpInt(1f), Theme.CARD_BORDER)
            setPadding(dpInt(13f), dpInt(11f), dpInt(13f), dpInt(11f))
            isClickable = true
            setOnClickListener { toggle.performClick() }
        }

        val textCol = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
        val titleTv = TextView(context).apply {
            text = title
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
        }
        val subTv = TextView(context).apply {
            text = subtitle
            typeface = AppFonts.sansRegular
            setTextColor(Theme.TEXT_MUTED)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
        }
        textCol.addView(titleTv)
        textCol.addView(subTv, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            topMargin = dpInt(2f)
        })

        row.addView(textCol, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dpInt(12f)
        })
        row.addView(toggle, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        return row
    }

    private fun buildAboutCard(): View {
        val card = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(14f), dpInt(1f), Theme.CARD_BORDER)
            setPadding(dpInt(14f), dpInt(13f), dpInt(14f), dpInt(13f))
        }

        val title = TextView(context).apply {
            text = "Acerca de CalculaR v3.1.1"
            typeface = AppFonts.sansBold
            setTextColor(Theme.ACCENT_PURPLE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
        }
        val desc = TextView(context).apply {
            text = "Motor matemático nativo en Rust + interfaz táctil nativa en Kotlin a 120 Hz. " +
                "Ecuaciones exactas y numéricas, sistemas lineales y no lineales sin ordenar (sin teclado del móvil), " +
                "pegar y copiar en LaTeX y Typst, tutorial táctil y 40 constantes físicas. " +
                "Basada en Schulrechner (GPL-3.0). 100% sin conexión y sin permisos."
            typeface = AppFonts.sansRegular
            setTextColor(Theme.TEXT_SECONDARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            setLineSpacing(dp(2f), 1f)
        }

        val linksRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        linksRow.addView(makeLinkButton("Schulrechner", "https://github.com/CardiJey/schulrechner"))
        linksRow.addView(makeLinkDot())
        linksRow.addView(makeLinkButton("F-Droid", "https://f-droid.org/packages/io.cardijey.schulrechner/"))
        linksRow.addView(makeLinkDot())
        linksRow.addView(makeLinkButton("Licencia GPL-3.0", "https://github.com/CardiJey/schulrechner/blob/main/LICENSE"))

        card.addView(title)
        card.addView(desc, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            topMargin = dpInt(5f)
            bottomMargin = dpInt(9f)
        })
        card.addView(linksRow)
        return card
    }

    private fun makeLinkButton(label: String, url: String): TextView = TextView(context).apply {
        text = label
        typeface = AppFonts.sansSemiBold
        setTextColor(Theme.ACCENT_PURPLE)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
        setPadding(dpInt(2f), dpInt(4f), dpInt(2f), dpInt(4f))
        isClickable = true
        setOnClickListener {
            performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
            onOpenUrl?.invoke(url)
        }
    }

    private fun makeLinkDot(): TextView = TextView(context).apply {
        text = "  ·  "
        setTextColor(Theme.TEXT_MUTED)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
    }

    private fun segmentParams(marginEnd: Int = 0): LinearLayout.LayoutParams =
        LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = marginEnd
        }

    private fun rowParams(): LinearLayout.LayoutParams =
        LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(12f)
        }
}

/**
 * Floating format picker overlay triggered by long-pressing a result or equation/system solution:
 * copy as Plain text, LaTeX, or Typst with live monospace preview.
 */
class CopyFormatOverlayView(context: Context) : FrameLayout(context) {

    var onCopyFormat: ((formatLabel: String, text: String) -> Unit)? = null

    var isOpen: Boolean = false
        private set

    private val density = context.resources.displayMetrics.density
    private fun dp(v: Float): Float = v * density
    private fun dpInt(v: Float): Int = (v * density).toInt()

    private val backdrop: View
    private val card: LinearLayout
    private val plainPreview: TextView
    private val latexPreview: TextView
    private val typstPreview: TextView

    private var currentPlain = ""
    private var currentLatex = ""
    private var currentTypst = ""

    init {
        visibility = GONE
        isClickable = true
        isFocusable = true

        backdrop = View(context).apply {
            setBackgroundColor(Theme.BACKDROP)
            alpha = 0f
            setOnClickListener { close() }
        }
        addView(backdrop, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))

        card = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            isClickable = true
            isFocusable = true
            elevation = dp(12f)
            setPadding(dpInt(16f), dpInt(14f), dpInt(16f), dpInt(14f))
            background = Theme.roundedDrawable(Theme.SHEET_BG, dp(20f), dpInt(1.2f), Theme.ACCENT_PURPLE_BORDER)
        }

        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val title = TextView(context).apply {
            text = "Copiar como…"
            typeface = AppFonts.sansBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
        }
        val closeBtn = VectorIconButton(context, VectorIconButton.IconKind.CLOSE, Theme.TEXT_SECONDARY).apply {
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                close()
            }
        }
        header.addView(title, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        header.addView(closeBtn, LinearLayout.LayoutParams(dpInt(30f), dpInt(30f)))
        card.addView(header, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(12f)
        })

        plainPreview = makePreviewView()
        latexPreview = makePreviewView()
        typstPreview = makePreviewView()

        card.addView(makeOptionRow("Texto normal", "Solo resultado (formato plano)", plainPreview) {
            onCopyFormat?.invoke("Texto", currentPlain)
            close()
        }, optionParams())
        card.addView(makeOptionRow("LaTeX", "Fórmula y resultado (.tex / Overleaf)", latexPreview) {
            onCopyFormat?.invoke("LaTeX", currentLatex)
            close()
        }, optionParams())
        card.addView(makeOptionRow("Typst", "Fórmula y resultado (.typ)", typstPreview) {
            onCopyFormat?.invoke("Typst", currentTypst)
            close()
        }, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))

        addView(
            card,
            LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT, Gravity.CENTER).apply {
                leftMargin = dpInt(22f)
                rightMargin = dpInt(22f)
            }
        )
    }

    fun show(plain: String, latex: String, typst: String) {
        currentPlain = plain
        currentLatex = latex.ifEmpty { plain }
        currentTypst = typst.ifEmpty { plain }
        plainPreview.text = currentPlain
        latexPreview.text = currentLatex
        typstPreview.text = currentTypst

        if (isOpen) return
        isOpen = true
        visibility = VISIBLE
        backdrop.animate().cancel()
        card.animate().cancel()
        backdrop.alpha = 0f
        card.alpha = 0f
        card.scaleX = 0.94f
        card.scaleY = 0.94f
        backdrop.animate().alpha(1f).setDuration(150L).start()
        card.animate().alpha(1f).scaleX(1f).scaleY(1f).setDuration(170L)
            .setInterpolator(DecelerateInterpolator()).start()
    }

    fun close() {
        if (!isOpen) return
        isOpen = false
        backdrop.animate().cancel()
        card.animate().cancel()
        backdrop.animate().alpha(0f).setDuration(120L).start()
        card.animate().alpha(0f).scaleX(0.95f).scaleY(0.95f).setDuration(120L)
            .withEndAction {
                if (!isOpen) visibility = GONE
            }
            .start()
    }

    private fun makePreviewView(): TextView = TextView(context).apply {
        typeface = AppFonts.monoMedium
        setTextColor(Theme.ACCENT_PURPLE)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
        maxLines = 6
        ellipsize = TextUtils.TruncateAt.END
    }

    private fun makeOptionRow(label: String, subtitle: String, preview: TextView, onClick: () -> Unit): View {
        val row = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dpInt(13f), dpInt(10f), dpInt(13f), dpInt(10f))
            background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(12f), dpInt(1f), Theme.CARD_BORDER)
            isClickable = true
            isFocusable = true
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                onClick()
            }
        }
        val top = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val labelTv = TextView(context).apply {
            text = label
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
        }
        val subTv = TextView(context).apply {
            text = subtitle
            typeface = AppFonts.sansRegular
            setTextColor(Theme.TEXT_MUTED)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f)
        }
        top.addView(labelTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        top.addView(subTv, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))

        row.addView(top)
        row.addView(preview, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            topMargin = dpInt(4f)
        })
        return row
    }

    private fun optionParams(): LinearLayout.LayoutParams =
        LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(8f)
        }
}
