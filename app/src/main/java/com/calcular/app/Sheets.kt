package com.calcular.app

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.os.Build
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
            setChecked(!isChecked, animate = true)
            onCheckedChange?.invoke(isChecked)
            Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
        }
    }

    override fun onDetachedFromWindow() {
        animator?.cancel()
        animator = null
        super.onDetachedFromWindow()
    }

    fun setChecked(checked: Boolean, animate: Boolean = false) {
        if (isChecked == checked && !animate) {
            if (animator?.isRunning != true) {
                progress = if (checked) 1f else 0f
                invalidate()
            }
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

        trackPaint.color = Theme.blend(Theme.PILL_IDLE_BG, Theme.EQUALS_END, progress)
        canvas.drawRoundRect(rectF, r, r, trackPaint)

        strokePaint.color = Theme.blend(Theme.PILL_IDLE_BORDER, Theme.ACCENT_PURPLE, progress)
        canvas.drawRoundRect(rectF, r, r, strokePaint)

        val thumbR = r - dp(3.2f)
        val minCx = pad + r
        val maxCx = w - pad - r
        val cx = minCx + (maxCx - minCx) * progress
        val cy = h * 0.5f
        thumbPaint.color = Theme.blend(Theme.TEXT_SECONDARY, Color.WHITE, progress)
        canvas.drawCircle(cx, cy, thumbR, thumbPaint)
    }
}

/**
 * Multi-row floating `f(x)` popup card directly above the utility strip:
 * - Row 1 (Hiperbólicas, always): `sinh | cosh | tanh | sinh⁻¹ | cosh⁻¹ | tanh⁻¹`
 * - Row 2 (Desplazadas del teclado en CMPLX): `Σ□ | Π□ | ∫□ | d/dx | %`
 * - Row 3 (Combinatoria, FACT y gráfica): `[mod] | nCr | nPr | FACT | Gráfica` (`mod` shown only in CMPLX)
 */
class FuncPopupBar(context: Context) : LinearLayout(context) {

    var onSelectKey: ((String) -> Unit)? = null
    var onToggleFact: (() -> Unit)? = null
    var onOpenGraph: (() -> Unit)? = null
    var onVisibilityChanged: ((Boolean) -> Unit)? = null

    var isOpen: Boolean = false
        private set

    private val density = context.resources.displayMetrics.density
    private fun dp(v: Float): Float = v * density
    private fun dpInt(v: Float): Int = (v * density).toInt()

    private val standardButtons = ArrayList<TextView>(15)
    private val graphButton: TextView
    private val modButton: TextView
    private val cmplxDisplacedRow: LinearLayout

    private var isCmplxActive = false

    init {
        orientation = VERTICAL
        visibility = GONE
        isClickable = true
        isFocusable = true
        elevation = dp(10f)
        setPadding(dpInt(7f), dpInt(7f), dpInt(7f), dpInt(7f))

        val gap = dpInt(4.5f)

        // Row 1: Hyperbolic functions
        val row1 = LinearLayout(context).apply {
            orientation = HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val hypItems = listOf(
            "sinh" to "key_sinh",
            "cosh" to "key_cosh",
            "tanh" to "key_tanh",
            "sinh⁻¹" to "key_asinh",
            "cosh⁻¹" to "key_acosh",
            "tanh⁻¹" to "key_atanh"
        )
        for (i in hypItems.indices) {
            val (label, keyCode) = hypItems[i]
            val btn = makeFuncButton(label) {
                close()
                onSelectKey?.invoke(keyCode)
            }
            standardButtons.add(btn)
            row1.addView(btn, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
                if (i < hypItems.lastIndex) rightMargin = gap
            })
        }
        addView(row1, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(5f)
        })

        // Row 2: Functions displaced from the scientific keypad while in CMPLX mode
        cmplxDisplacedRow = LinearLayout(context).apply {
            orientation = HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            visibility = GONE
        }
        val displacedItems = listOf(
            "Σ□" to "key_sum",
            "Π□" to "key_prod",
            "∫□" to "key_integ",
            "d/dx" to "key_deriv",
            "%" to "key_perc"
        )
        for (i in displacedItems.indices) {
            val (label, keyCode) = displacedItems[i]
            val btn = makeFuncButton(label) {
                close()
                onSelectKey?.invoke(keyCode)
            }
            standardButtons.add(btn)
            cmplxDisplacedRow.addView(btn, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
                if (i < displacedItems.lastIndex) rightMargin = gap
            })
        }
        addView(cmplxDisplacedRow, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(5f)
        })

        // Row 3: [mod (CMPLX only)] | nCr | nPr | FACT | Gráfica
        val row3 = LinearLayout(context).apply {
            orientation = HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        modButton = makeFuncButton("mod") {
            close()
            onSelectKey?.invoke("key_mod")
        }.apply {
            visibility = GONE
        }
        standardButtons.add(modButton)
        row3.addView(modButton, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = gap
        })

        val combItems = listOf(
            "nCr" to "key_ncr",
            "nPr" to "key_npr"
        )
        for (i in combItems.indices) {
            val (label, keyCode) = combItems[i]
            val btn = makeFuncButton(label) {
                close()
                onSelectKey?.invoke(keyCode)
            }
            standardButtons.add(btn)
            row3.addView(btn, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
                rightMargin = gap
            })
        }
        val factButton = makeFuncButton("FACT") {
            close()
            onToggleFact?.invoke()
        }
        standardButtons.add(factButton)
        row3.addView(factButton, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = gap
        })
        graphButton = makeFuncButton("Gráfica") {
            close()
            onOpenGraph?.invoke()
        }
        row3.addView(graphButton, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1.24f))
        addView(row3, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))

        applyTheme()
    }

    fun updateIndicators(ind: Indicators) {
        isCmplxActive = ind.cmplx
        cmplxDisplacedRow.visibility = if (isCmplxActive) VISIBLE else GONE
        modButton.visibility = if (isCmplxActive) VISIBLE else GONE
    }

    fun applyTheme() {
        background = Theme.roundedDrawable(
            fillColor = Theme.CARD_ELEVATED,
            radiusPx = dp(16f),
            strokeWidthPx = dpInt(1.2f),
            strokeColor = Theme.ACCENT_PURPLE_BORDER
        )
        for (btn in standardButtons) {
            btn.setTextColor(Theme.TEXT_PRIMARY)
            btn.background = Theme.roundedDrawable(Theme.SCI_KEY, dp(10f), dpInt(1f), Theme.SCI_KEY_RIM)
        }
        graphButton.setTextColor(Theme.ACCENT_PURPLE)
        graphButton.background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(10f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
    }

    private fun makeFuncButton(label: String, onClick: () -> Unit): TextView = TextView(context).apply {
        text = label
        typeface = AppFonts.sansSemiBold
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
        gravity = Gravity.CENTER
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
        setPadding(dpInt(3f), dpInt(8.5f), dpInt(3f), dpInt(8.5f))
        isClickable = true
        isFocusable = true
        setOnClickListener {
            Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
            onClick()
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
    protected val handleView: View
    protected var bottomInsetPx: Int = 0
    protected var leftInsetPx: Int = 0
    protected var rightInsetPx: Int = 0

    var isOpen: Boolean = false
        private set
    private var themeDirty: Boolean = false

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

        handleView = View(context).apply {
            background = Theme.roundedDrawable(Theme.CARD_BORDER, dp(3f))
        }
        panel.addView(
            handleView,
            LinearLayout.LayoutParams(dpInt(38f), dpInt(4.5f)).apply {
                gravity = Gravity.CENTER_HORIZONTAL
                bottomMargin = dpInt(10f)
            }
        )
    }

    fun applyTheme() {
        if (!isOpen) {
            themeDirty = true
            return
        }
        applyThemeNow()
    }

    protected fun applyThemeNow() {
        themeDirty = false
        backdrop.setBackgroundColor(Theme.BACKDROP)
        panel.background = Theme.topRoundedDrawable(Theme.SHEET_BG, dp(24f), dpInt(1f), Theme.DISPLAY_RIM)
        handleView.background = Theme.roundedDrawable(Theme.CARD_BORDER, dp(3f))
        onApplyTheme()
    }

    protected open fun onApplyTheme() {}

    fun applyInsets(leftPx: Int, rightPx: Int, bottomPx: Int) {
        val bottomChanged = bottomInsetPx != bottomPx
        val horizChanged = leftInsetPx != leftPx || rightInsetPx != rightPx
        if (!bottomChanged && !horizChanged) return
        leftInsetPx = leftPx
        rightInsetPx = rightPx
        bottomInsetPx = bottomPx
        panel.setPadding(
            dpInt(16f) + leftInsetPx,
            dpInt(10f),
            dpInt(16f) + rightInsetPx,
            dpInt(16f) + bottomInsetPx
        )
        onViewportChanged(width, height, bottomInsetPx)
    }

    fun applyBottomInset(insetPx: Int) {
        applyInsets(leftInsetPx, rightInsetPx, insetPx)
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (w > 0 && h > 0) {
            onViewportChanged(w, h, bottomInsetPx)
        }
    }

    protected open fun onViewportChanged(w: Int, h: Int, bottomInsetPx: Int) {}

    protected fun computeDynamicScrollMaxHeight(
        viewportH: Int,
        insetPx: Int,
        chromeOverheadDp: Float,
        ratio: Float
    ): Int {
        val refH = if (viewportH > 0) viewportH else context.resources.displayMetrics.heightPixels
        val avail = (refH - insetPx - dpInt(chromeOverheadDp)).coerceAtLeast(dpInt(110f))
        return minOf((refH * ratio).toInt(), avail)
    }

    protected fun hideKeyboard() {
        val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
        imm?.hideSoftInputFromWindow(windowToken, 0)
        clearFocus()
    }

    open fun onOpened() {}
    open fun onClosed() {}

    fun open() {
        if (isOpen) return
        if (themeDirty) applyThemeNow()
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
 * whenever screen orientation, split-screen size, or the soft keyboard (IME) changes.
 */
internal class MaxHeightScrollView(
    context: Context,
    initialMaxHeightPx: Int
) : ScrollView(context) {

    var maxHeightPx: Int = initialMaxHeightPx
        set(value) {
            val coerced = value.coerceAtLeast(1)
            if (field != coerced) {
                field = coerced
                requestLayout()
            }
        }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val cappedSpec = MeasureSpec.makeMeasureSpec(maxHeightPx, MeasureSpec.AT_MOST)
        super.onMeasure(widthMeasureSpec, cappedSpec)
    }
}

/**
 * Variables & Memory Sheet (`A–F, x, y, M`):
 * Tap to insert, `Guardar` (STO) to store active result/solution/Ans,
 * and `Limpiar` on `x` (plus any defined variable).
 */
class VariablesSheetView(context: Context) : BaseBottomSheet(context) {

    var onInsertVar: ((String) -> Unit)? = null
    var onStoreVar: ((String) -> Unit)? = null
    var onClearVar: ((String) -> Unit)? = null

    private val titleTv: TextView
    private val subtitleTv: TextView
    private val closeBtn: VectorIconButton
    private val listContainer: LinearLayout
    private val scrollView: MaxHeightScrollView
    private val preferredOrder = listOf("X", "Y", "M", "A", "B", "C", "D", "E", "F")
    private var lastVariables: List<VariableItem> = emptyList()

    init {
        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        titleTv = TextView(context).apply {
            text = "Variables y memoria"
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 18.5f)
        }
        closeBtn = VectorIconButton(context, VectorIconButton.IconKind.CLOSE, Theme.TEXT_SECONDARY).apply {
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                close()
            }
        }
        header.addView(titleTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        header.addView(closeBtn, LinearLayout.LayoutParams(dpInt(32f), dpInt(32f)))
        panel.addView(header, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(6f)
        })

        subtitleTv = TextView(context).apply {
            text = "Desliza 7–9, 4–6, 1 para escribir · desliza Variables para STO →"
            typeface = AppFonts.sansRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.8f)
        }
        panel.addView(subtitleTv, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(12f)
        })

        listContainer = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
        }
        val initialMaxH = (context.resources.displayMetrics.heightPixels * 0.62f).toInt()
        scrollView = MaxHeightScrollView(context, initialMaxH).apply {
            isVerticalScrollBarEnabled = true
            overScrollMode = OVER_SCROLL_NEVER
            addView(listContainer, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }
        panel.addView(scrollView, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))

        applyThemeNow()
    }

    override fun onViewportChanged(w: Int, h: Int, bottomInsetPx: Int) {
        val ratio = if (w > h && w > 0) 0.68f else 0.62f
        scrollView.maxHeightPx = computeDynamicScrollMaxHeight(h, bottomInsetPx, 150f, ratio)
    }

    override fun onApplyTheme() {
        titleTv.setTextColor(Theme.TEXT_PRIMARY)
        subtitleTv.setTextColor(Theme.TEXT_MUTED)
        closeBtn.applyTheme(Theme.TEXT_SECONDARY)
        if (lastVariables.isNotEmpty() || listContainer.childCount > 0) {
            updateVariables(lastVariables)
        }
    }

    fun updateVariables(variables: List<VariableItem>) {
        lastVariables = variables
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
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                onInsertVar?.invoke(item.name)
                close()
            }
        }

        val topRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }

        val badge = TextView(context).apply {
            text = item.displayLabel
            typeface = if (item.isItalic) AppFonts.monoItalic else AppFonts.monoBold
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
        val valueText: CharSequence = when {
            isX && !item.isUserDefined -> "Vacía (incógnita)"
            !item.hasValue && !item.isUserDefined -> "0"
            else -> Theme.formatGroupedCharSequence(item.displayText)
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
            makeActionChip("Guardar", Theme.OP_KEY_TEXT, Theme.OP_KEY, Theme.OP_KEY_RIM) {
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
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                onClick()
            }
        }
}

/**
 * Searchable Physical Constants Sheet (`Constantes físicas`):
 * Populated from Rust's CODATA 2018/2022 single source of truth via `setConstants`.
 * Pre-creates card views once and toggles visibility during accent-insensitive search.
 */
class ConstantsSheetView(context: Context) : BaseBottomSheet(context) {

    var onSelectConstant: ((Int) -> Unit)? = null

    private class ConstantCardHolder(
        val item: PhysicalConstantItem,
        val searchHaystack: String,
        val cardView: View
    )

    private val titleTv: TextView
    private val closeBtn: VectorIconButton
    private val searchBox: LinearLayout
    private val searchEdit: EditText
    private val clearSearchBtn: TextView
    private val countPill: TextView
    private val listContainer: LinearLayout
    private val emptyLabel: TextView
    private val scrollView: MaxHeightScrollView

    private var currentItems: List<PhysicalConstantItem> = emptyList()
    private val cardHolders = ArrayList<ConstantCardHolder>(40)

    init {
        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        titleTv = TextView(context).apply {
            text = "Constantes físicas"
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 18.5f)
        }
        countPill = TextView(context).apply {
            text = "0"
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
            setPadding(dpInt(8f), dpInt(3f), dpInt(8f), dpInt(3f))
        }
        closeBtn = VectorIconButton(context, VectorIconButton.IconKind.CLOSE, Theme.TEXT_SECONDARY).apply {
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                close()
            }
        }
        header.addView(titleTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        header.addView(countPill, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
            rightMargin = dpInt(8f)
        })
        header.addView(closeBtn, LinearLayout.LayoutParams(dpInt(32f), dpInt(32f)))
        panel.addView(header, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(10f)
        })

        // Search Bar
        searchBox = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dpInt(12f), dpInt(2f), dpInt(8f), dpInt(2f))
        }

        searchEdit = EditText(context).apply {
            hint = "Buscar constante (ej. gravedad, luz, Planck)..."
            typeface = AppFonts.sansRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
            isSingleLine = true
            background = null
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            imeOptions = EditorInfo.IME_ACTION_SEARCH
            setPadding(0, dpInt(9f), dpInt(6f), dpInt(9f))
            setOnFocusChangeListener { _, hasFocus ->
                styleSearchBox(hasFocus)
            }
            setOnEditorActionListener { _, actionId, _ ->
                if (actionId == EditorInfo.IME_ACTION_SEARCH || actionId == EditorInfo.IME_ACTION_DONE) {
                    hideKeyboard()
                    true
                } else {
                    false
                }
            }
        }

        clearSearchBtn = TextView(context).apply {
            text = "×"
            typeface = AppFonts.sansBold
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
                applyFilter(query)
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
        emptyLabel = TextView(context).apply {
            typeface = AppFonts.sansRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
            gravity = Gravity.CENTER
            setPadding(0, dpInt(28f), 0, dpInt(28f))
            visibility = GONE
        }
        listContainer.addView(emptyLabel, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))

        val screenH = context.resources.displayMetrics.heightPixels
        scrollView = MaxHeightScrollView(context, (screenH * 0.56f).toInt()).apply {
            isVerticalScrollBarEnabled = true
            overScrollMode = OVER_SCROLL_NEVER
            addView(listContainer, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }
        panel.addView(scrollView, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))

        applyThemeNow()
    }

    fun setConstants(items: List<PhysicalConstantItem>) {
        currentItems = items
        rebuildCardViews()
        applyFilter(searchEdit.text?.toString() ?: "")
    }

    override fun onViewportChanged(w: Int, h: Int, bottomInsetPx: Int) {
        val ratio = if (w > h && w > 0) 0.62f else 0.56f
        scrollView.maxHeightPx = computeDynamicScrollMaxHeight(h, bottomInsetPx, 170f, ratio)
    }

    override fun onApplyTheme() {
        titleTv.setTextColor(Theme.TEXT_PRIMARY)
        countPill.setTextColor(Theme.ACCENT_PURPLE)
        countPill.background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(8f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
        closeBtn.applyTheme(Theme.TEXT_SECONDARY)
        styleSearchBox(searchEdit.hasFocus())
        searchEdit.setHintTextColor(Theme.TEXT_MUTED)
        searchEdit.setTextColor(Theme.TEXT_PRIMARY)
        clearSearchBtn.setTextColor(Theme.TEXT_SECONDARY)
        emptyLabel.setTextColor(Theme.TEXT_MUTED)
        if (currentItems.isNotEmpty()) {
            rebuildCardViews()
            applyFilter(searchEdit.text?.toString() ?: "")
        }
    }

    private fun styleSearchBox(focused: Boolean) {
        searchBox.background = Theme.roundedDrawable(
            fillColor = Theme.INPUT_BG,
            radiusPx = dp(12f),
            strokeWidthPx = dpInt(if (focused) 1.3f else 1f),
            strokeColor = if (focused) Theme.INPUT_BORDER_FOCUSED else Theme.INPUT_BORDER
        )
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

    private fun rebuildCardViews() {
        listContainer.removeAllViews()
        cardHolders.clear()
        for (item in currentItems) {
            val card = createConstantCard(item)
            val haystack = item.searchHaystack.ifEmpty {
                normalizeQuery(
                    "${item.number} ${item.symbol} ${item.text}${item.sub} ${item.asciiAlias} ${item.name} ${item.displayValueAndUnit}"
                )
            }
            cardHolders.add(ConstantCardHolder(item, haystack, card))
            listContainer.addView(
                card,
                LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                    bottomMargin = dpInt(7f)
                }
            )
        }
        listContainer.addView(emptyLabel, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
    }

    private fun applyFilter(query: String) {
        val normalized = normalizeQuery(query.trim())
        val tokens = if (normalized.isEmpty()) emptyList() else normalized.split(' ').filter { it.isNotEmpty() }

        var matches = 0
        for (holder in cardHolders) {
            val matched = tokens.isEmpty() || tokens.all { holder.searchHaystack.contains(it) }
            holder.cardView.visibility = if (matched) VISIBLE else GONE
            if (matched) matches++
        }

        countPill.text = matches.toString()
        if (matches == 0) {
            emptyLabel.text = if (query.isBlank()) {
                "No hay constantes disponibles."
            } else {
                "No se encontraron constantes para «$query»."
            }
            emptyLabel.visibility = VISIBLE
        } else {
            emptyLabel.visibility = GONE
        }
        scrollView.scrollTo(0, 0)
    }

    private fun createConstantCard(entry: PhysicalConstantItem): View {
        val card = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dpInt(11f), dpInt(9f), dpInt(11f), dpInt(9f))
            background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(12f), dpInt(1f), Theme.CARD_BORDER)
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                onSelectConstant?.invoke(entry.number)
                close()
            }
        }

        val symDisplay = entry.symbol.ifEmpty { entry.text + entry.sub }
        val symBadge = TextView(context).apply {
            text = symDisplay
            typeface = if (!entry.italic) AppFonts.monoBold else AppFonts.monoItalic
            setTextColor(Theme.MATH_CONST)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, if (symDisplay.length >= 3) 12.5f else 15f)
            gravity = Gravity.CENTER
            background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(9f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
        }

        val textCol = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
        }
        val nameTv = TextView(context).apply {
            text = entry.name
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        val valueTv = TextView(context).apply {
            text = entry.displayValueAndUnit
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
 * Visual History bottom sheet rendering numeric calculations, solved equations,
 * and solved systems natively in 2D math.
 */
class HistorySheetView(context: Context) : BaseBottomSheet(context) {

    var onSelectHistory: ((index: Int) -> Unit)? = null
    var onInsertHistoryResult: ((index: Int, setIndex: Int, solIndex: Int) -> Unit)? = null
    var onCopyText: ((String) -> Unit)? = null
    var onLongPressCopy: ((index: Int, plain: String, latex: String, typst: String) -> Unit)? = null
    var onClearHistory: (() -> Unit)? = null

    private val titleTv: TextView
    private val closeBtn: VectorIconButton
    private val listContainer: LinearLayout
    private val emptyLabel: TextView
    private val clearBtn: TextView
    private val scrollView: MaxHeightScrollView

    private var lastItems: List<HistoryItem> = emptyList()
    private var lastPreferDecimals: Boolean = false

    init {
        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }

        titleTv = TextView(context).apply {
            text = "Historial"
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 19f)
        }

        clearBtn = TextView(context).apply {
            text = "Limpiar"
            typeface = AppFonts.sansSemiBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            setPadding(dpInt(12f), dpInt(6f), dpInt(12f), dpInt(6f))
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                onClearHistory?.invoke()
            }
        }

        closeBtn = VectorIconButton(context, VectorIconButton.IconKind.CLOSE, Theme.TEXT_SECONDARY).apply {
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                close()
            }
        }

        header.addView(titleTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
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
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            gravity = Gravity.CENTER
            setPadding(0, dpInt(36f), 0, dpInt(36f))
        }

        listContainer = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
        }

        val initialMaxH = (context.resources.displayMetrics.heightPixels * 0.62f).toInt()
        scrollView = MaxHeightScrollView(context, initialMaxH).apply {
            isVerticalScrollBarEnabled = true
            overScrollMode = OVER_SCROLL_NEVER
            visibility = GONE
            addView(listContainer, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }

        panel.addView(emptyLabel, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        panel.addView(scrollView, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))

        applyThemeNow()
    }

    override fun onViewportChanged(w: Int, h: Int, bottomInsetPx: Int) {
        val ratio = if (w > h && w > 0) 0.68f else 0.62f
        scrollView.maxHeightPx = computeDynamicScrollMaxHeight(h, bottomInsetPx, 130f, ratio)
    }

    override fun onApplyTheme() {
        titleTv.setTextColor(Theme.TEXT_PRIMARY)
        clearBtn.setTextColor(Theme.ACTION_TEXT)
        clearBtn.background = Theme.roundedDrawable(Theme.ACTION_KEY, dp(10f))
        closeBtn.applyTheme(Theme.TEXT_SECONDARY)
        emptyLabel.setTextColor(Theme.TEXT_MUTED)
        updateHistory(lastItems, lastPreferDecimals)
    }

    fun updateHistory(items: List<HistoryItem>, preferDecimals: Boolean = false) {
        lastItems = items
        lastPreferDecimals = preferDecimals
        listContainer.removeAllViews()
        val hasItems = items.isNotEmpty()
        emptyLabel.visibility = if (hasItems) GONE else VISIBLE
        scrollView.visibility = if (hasItems) VISIBLE else GONE
        clearBtn.visibility = if (hasItems) VISIBLE else GONE

        for (i in items.indices.reversed()) {
            val item = items[i]
            val card = if (item.isSystem) {
                createSystemHistoryCard(item, preferDecimals)
            } else {
                createHistoryCard(item, preferDecimals)
            }
            listContainer.addView(card, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = dpInt(10f)
            })
        }
    }

    private fun wrapMathScroll(view: MiniMathView, rightAlign: Boolean = false): HorizontalScrollView =
        HorizontalScrollView(context).apply {
            isHorizontalScrollBarEnabled = false
            overScrollMode = OVER_SCROLL_NEVER
            isFillViewport = rightAlign
            val gravity = if (rightAlign) Gravity.END or Gravity.CENTER_VERTICAL else Gravity.START or Gravity.CENTER_VERTICAL
            addView(view, FrameLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT, gravity))
        }

    private fun createSystemHistoryCard(item: HistoryItem, preferDecimals: Boolean): View {
        val res = item.systemResult
        val showExact = !preferDecimals
        val onSelect: () -> Unit = {
            onSelectHistory?.invoke(item.index)
            close()
        }

        val card = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            background = Theme.roundedDrawable(
                fillColor = Theme.CARD_ELEVATED,
                radiusPx = dp(14f),
                strokeWidthPx = dpInt(1f),
                strokeColor = Theme.ACCENT_PURPLE_BORDER
            )
            setPadding(dpInt(14f), dpInt(11f), dpInt(14f), dpInt(11f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                onSelect()
            }
        }

        val badgeRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val sysTag = TextView(context).apply {
            text = "Sistema"
            typeface = AppFonts.sansBold
            setTextColor(Theme.ACCENT_PURPLE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10f)
            setPadding(dpInt(7f), dpInt(2.5f), dpInt(7f), dpInt(2.5f))
            background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(7f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
        }
        badgeRow.addView(sysTag)

        val statusMsg = res.message.ifEmpty {
            when (res.status) {
                "unique" -> "Solución única"
                "multiple" -> "${res.sets.size} soluciones"
                "inconsistent" -> "Sin solución"
                "infinite" -> "Infinitas soluciones"
                else -> item.solutionNote
            }
        }
        if (statusMsg.isNotEmpty()) {
            val isComplex = res.sets.any { s -> s.values.any { it.isComplex } }
            val (fg, bg, border) = when {
                res.status == "inconsistent" -> Triple(Theme.ERROR_TEXT, Theme.ERROR_BG, Theme.ERROR_BORDER)
                res.status == "infinite" -> Triple(Theme.SHIFT_GOLD, Theme.SHIFT_BG, Theme.SHIFT_BORDER)
                isComplex -> Triple(Theme.CMPLX_CYAN, Theme.CMPLX_BG, Theme.CMPLX_BORDER)
                else -> Triple(Theme.TEXT_SECONDARY, Theme.PILL_IDLE_BG, Theme.PILL_IDLE_BORDER)
            }
            val noteTag = TextView(context).apply {
                text = statusMsg
                typeface = AppFonts.sansSemiBold
                setTextColor(fg)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 10f)
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
                setPadding(dpInt(7f), dpInt(2.5f), dpInt(7f), dpInt(2.5f))
                background = Theme.roundedDrawable(bg, dp(7f), dpInt(1f), border)
            }
            badgeRow.addView(noteTag, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                leftMargin = dpInt(6f)
            })
        }
        card.addView(badgeRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(6f)
        })

        // Stacked system equations in scrollable 2D math
        for (eqIdx in item.systemEquations.indices) {
            val eqSlot = item.systemEquations[eqIdx]
            val eqRow = LinearLayout(context).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            val idxTv = TextView(context).apply {
                text = "${eqIdx + 1}."
                typeface = AppFonts.sansSemiBold
                setTextColor(Theme.TEXT_MUTED)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
                setPadding(0, 0, dpInt(6f), 0)
            }
            val eqMath = MiniMathView(context, textSizeSp = 14.5f, textColor = Theme.TEXT_SECONDARY, rightAlign = false).apply {
                setSlot(eqSlot)
                isClickable = true
                setOnClickListener {
                    Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                    onSelect()
                }
            }
            eqRow.addView(idxTv, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
            eqRow.addView(wrapMathScroll(eqMath), LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
            card.addView(eqRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = if (eqIdx < item.systemEquations.lastIndex) dpInt(3f) else dpInt(7f)
            })
        }

        val bottomRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val hasCopy = item.outputCopyText.isNotEmpty() || res.copyLatex.isNotEmpty() || res.copyTypst.isNotEmpty()
        if (hasCopy) {
            val copyPlain = item.outputCopyText.ifEmpty { statusMsg }
            val copyLatex = item.outputCopyLatex.ifEmpty { res.copyLatex }
            val copyTypst = item.outputCopyTypst.ifEmpty { res.copyTypst }
            bottomRow.addView(
                makeCopyChip(item.index, copyPlain, copyLatex, copyTypst),
                LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                    rightMargin = dpInt(10f)
                }
            )
        }

        if (res.sets.isNotEmpty()) {
            val solsBox = LinearLayout(context).apply {
                orientation = LinearLayout.VERTICAL
            }
            val maxSets = minOf(res.sets.size, 2)
            for (sIdx in 0 until maxSets) {
                val set = res.sets[sIdx]
                if (res.sets.size > 1) {
                    val setHdr = TextView(context).apply {
                        text = "Solución ${sIdx + 1}"
                        typeface = AppFonts.sansSemiBold
                        setTextColor(Theme.TEXT_MUTED)
                        setTextSize(TypedValue.COMPLEX_UNIT_SP, 10f)
                    }
                    solsBox.addView(setHdr, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                        if (sIdx > 0) topMargin = dpInt(4f)
                        bottomMargin = dpInt(2f)
                    })
                }
                for (vIdx in set.values.indices) {
                    val sol = set.values[vIdx]
                    val solRow = LinearLayout(context).apply {
                        orientation = LinearLayout.HORIZONTAL
                        gravity = Gravity.CENTER_VERTICAL
                    }
                    val lbl = TextView(context).apply {
                        text = "${sol.label} ="
                        typeface = AppFonts.monoBold
                        setTextColor(if (sol.isComplex) Theme.CMPLX_CYAN else Theme.ACCENT_PURPLE)
                        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
                        setPadding(0, 0, dpInt(7f), 0)
                    }
                    val slotToShow = if (showExact && sol.exactSlot.nodes.isNotEmpty()) sol.exactSlot else sol.decimalSlot
                    val mv = MiniMathView(context, textSizeSp = 15.5f, textColor = Theme.TEXT_RESULT, rightAlign = false).apply {
                        setSlot(slotToShow)
                        isClickable = true
                        setOnClickListener {
                            Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                            onSelect()
                        }
                    }
                    solRow.addView(lbl, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
                    solRow.addView(wrapMathScroll(mv), LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
                    solRow.addView(
                        makePlusInsertChip(item.index, sIdx, vIdx),
                        LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                            leftMargin = dpInt(6f)
                        }
                    )
                    solsBox.addView(solRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                        if (vIdx < set.values.lastIndex) bottomMargin = dpInt(2f)
                    })
                }
            }
            if (res.sets.size > maxSets) {
                val moreTv = TextView(context).apply {
                    text = "+${res.sets.size - maxSets} soluciones más…"
                    typeface = AppFonts.sansRegular
                    setTextColor(Theme.TEXT_MUTED)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
                }
                solsBox.addView(moreTv, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                    topMargin = dpInt(3f)
                })
            }
            bottomRow.addView(solsBox, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        } else if (statusMsg.isNotEmpty()) {
            val noteTv = TextView(context).apply {
                text = statusMsg
                typeface = AppFonts.sansMedium
                setTextColor(if (res.status == "inconsistent") Theme.ERROR_TEXT else Theme.TEXT_SECONDARY)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
                gravity = Gravity.END
            }
            bottomRow.addView(noteTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        }
        card.addView(bottomRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))

        return card
    }

    private fun createHistoryCard(item: HistoryItem, preferDecimals: Boolean): View {
        val isEq = item.isEquation || item.solutions.isNotEmpty() || item.solutionNote.isNotEmpty()
        val showExact = !preferDecimals
        val onSelect: () -> Unit = {
            onSelectHistory?.invoke(item.index)
            close()
        }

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
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                onSelect()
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
                val isComplex = item.hasComplexSolutions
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
            isClickable = true
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                onSelect()
            }
        }
        card.addView(
            wrapMathScroll(exprView, rightAlign = false),
            LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = dpInt(6f)
            }
        )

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
                val slotToShow = if (showExact && sol.exactSlot.nodes.isNotEmpty()) sol.exactSlot else sol.decimalSlot
                val mv = MiniMathView(context, textSizeSp = 16.5f, textColor = Theme.TEXT_RESULT, rightAlign = false).apply {
                    setSlot(slotToShow)
                    isClickable = true
                    setOnClickListener {
                        Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                        onSelect()
                    }
                }
                solRow.addView(lbl, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
                solRow.addView(wrapMathScroll(mv, rightAlign = false), LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
                solRow.addView(
                    makePlusInsertChip(item.index, 0, sIdx),
                    LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                        leftMargin = dpInt(6f)
                    }
                )
                solsBox.addView(solRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                    if (sIdx < item.solutions.lastIndex) bottomMargin = dpInt(3f)
                })
            }

            val bottomRow = LinearLayout(context).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            if (item.outputCopyText.isNotEmpty()) {
                bottomRow.addView(
                    makeCopyChip(
                        item.index,
                        item.outputCopyText,
                        item.outputCopyLatex,
                        item.outputCopyTypst
                    ),
                    LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                        rightMargin = dpInt(10f)
                    }
                )
            }
            bottomRow.addView(solsBox, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
            card.addView(bottomRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        } else {
            val bottomRow = LinearLayout(context).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            if (item.outputCopyText.isNotEmpty()) {
                bottomRow.addView(
                    makeCopyChip(
                        item.index,
                        item.outputCopyText,
                        item.outputCopyLatex,
                        item.outputCopyTypst
                    ),
                    LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                        rightMargin = dpInt(6f)
                    }
                )
                bottomRow.addView(
                    makeInsertResultChip(item.index, 0, 0),
                    LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                        rightMargin = dpInt(8f)
                    }
                )
            }
            if (item.outputSlot.nodes.isNotEmpty()) {
                val resultView = MiniMathView(context, textSizeSp = 18f, textColor = Theme.TEXT_RESULT, rightAlign = true).apply {
                    setSlot(item.outputSlot)
                    isClickable = true
                    setOnClickListener {
                        Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                        onSelect()
                    }
                }
                bottomRow.addView(wrapMathScroll(resultView, rightAlign = true), LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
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

    private fun makeInsertResultChip(index: Int, setIndex: Int, solIndex: Int): TextView = TextView(context).apply {
        text = "Insertar"
        typeface = AppFonts.sansSemiBold
        setTextColor(Theme.TEXT_PRIMARY)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
        setPadding(dpInt(9f), dpInt(5f), dpInt(9f), dpInt(5f))
        background = Theme.roundedDrawable(Theme.PILL_IDLE_BG, dp(8f), dpInt(1f), Theme.PILL_IDLE_BORDER)
        isClickable = true
        isFocusable = true
        setOnClickListener {
            Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
            onInsertHistoryResult?.invoke(index, setIndex, solIndex)
            close()
        }
    }

    private fun makePlusInsertChip(index: Int, setIndex: Int, solIndex: Int): TextView = TextView(context).apply {
        text = "+"
        typeface = AppFonts.sansBold
        setTextColor(Theme.ACCENT_PURPLE)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
        gravity = Gravity.CENTER
        minWidth = dpInt(26f)
        setPadding(dpInt(7f), dpInt(2f), dpInt(7f), dpInt(2f))
        background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(7f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
        isClickable = true
        isFocusable = true
        setOnClickListener {
            Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
            onInsertHistoryResult?.invoke(index, setIndex, solIndex)
            close()
        }
    }

    private fun makeCopyChip(index: Int, plain: String, latex: String, typst: String): TextView = TextView(context).apply {
        text = "Copiar"
        typeface = AppFonts.sansSemiBold
        setTextColor(Theme.ACCENT_PURPLE)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
        setPadding(dpInt(10f), dpInt(5f), dpInt(10f), dpInt(5f))
        background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(8f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
        isClickable = true
        isLongClickable = true
        setOnClickListener {
            Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
            onCopyText?.invoke(plain)
        }
        setOnLongClickListener {
            Theme.performHaptic(this, HapticFeedbackConstants.LONG_PRESS)
            onLongPressCopy?.invoke(index, plain, latex, typst)
            true
        }
    }
}

/**
 * Spanish Settings bottom sheet (Ajustes) for CalculaR:
 * Theme selector (Oscuro / AMOLED / Claro / Dinámico), Haptics toggle,
 * Decimal separator, Prefer decimals toggle, Angle mode, Calculation mode,
 * Rounding modes (Automático / Científico / Fijo 0–9), Tutorial replay, and dynamic About card.
 */
class SettingsSheetView(context: Context) : BaseBottomSheet(context) {

    var onThemeChanged: ((AppTheme) -> Unit)? = null
    var onHapticsChanged: ((Boolean) -> Unit)? = null
    var onHapticStrengthChanged: ((HapticStrength) -> Unit)? = null
    var onThousandsGroupingChanged: ((Boolean) -> Unit)? = null
    var onDecimalSeparatorChanged: ((String) -> Unit)? = null
    var onPreferDecimalsChanged: ((Boolean) -> Unit)? = null
    var onAngleModeChanged: ((String) -> Unit)? = null
    var onCalcModeChanged: ((String) -> Unit)? = null
    var onRoundingModeChanged: ((String) -> Unit)? = null
    var onAllowDenomRadicalsChanged: ((Boolean) -> Unit)? = null
    var onReplayTutorial: (() -> Unit)? = null
    var onOpenUrl: ((String) -> Unit)? = null

    private val titleTv: TextView
    private val closeBtn: VectorIconButton
    private val scrollView: MaxHeightScrollView

    private val sectionLabels = ArrayList<TextView>(8)
    private val toggleCardViews = ArrayList<LinearLayout>(4)
    private val toggleTitleViews = ArrayList<TextView>(4)
    private val toggleSubViews = ArrayList<TextView>(4)

    private val themePills = LinkedHashMap<AppTheme, TextView>(4)
    private val hapticsRow: View
    private val hapticsSwitch: PurpleToggleSwitch
    private val hapticStrengthRow: LinearLayout
    private val hapticStrengthPills = LinkedHashMap<HapticStrength, TextView>(3)
    private val thousandsSwitch: PurpleToggleSwitch

    private val dotPill: TextView
    private val commaPill: TextView
    private val preferDecimalsSwitch: PurpleToggleSwitch
    private val allowDenomRadicalsSwitch: PurpleToggleSwitch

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

    private lateinit var tutorialRow: LinearLayout
    private lateinit var tutorialTitleTv: TextView
    private lateinit var tutorialSubTv: TextView
    private lateinit var tutorialBadgeTv: TextView

    private lateinit var aboutCard: LinearLayout
    private lateinit var aboutTitleTv: TextView
    private lateinit var aboutDescTv: TextView
    private val linkButtons = ArrayList<TextView>(4)
    private val linkDots = ArrayList<TextView>(3)

    private var currentIndicators = Indicators()
    private var currentThemeSelection = Theme.currentTheme
    private var currentHapticsEnabled = Theme.hapticsEnabled
    private var currentHapticStrength = Theme.hapticStrength
    private var currentThousandsGrouping = Theme.thousandsGroupingEnabled

    init {
        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        titleTv = TextView(context).apply {
            text = "Ajustes"
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 19f)
        }
        closeBtn = VectorIconButton(context, VectorIconButton.IconKind.CLOSE, Theme.TEXT_SECONDARY).apply {
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                close()
            }
        }
        header.addView(titleTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        header.addView(closeBtn, LinearLayout.LayoutParams(dpInt(32f), dpInt(32f)))
        panel.addView(header, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(12f)
        })

        val body = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
        }

        // 1. Theme selector
        body.addView(makeSectionLabel("Tema visual"))
        val themeRow = makePillRow()
        val allThemes = AppTheme.entries
        for (i in allThemes.indices) {
            val t = allThemes[i]
            val pill = makeSegmentPill(t.labelEs, compact = true) {
                currentThemeSelection = t
                onThemeChanged?.invoke(t)
            }
            themePills[t] = pill
            themeRow.addView(pill, segmentParams(marginEnd = if (i < allThemes.lastIndex) dpInt(5f) else 0))
        }
        body.addView(themeRow, rowParams())

        // 2. Haptics toggle & intensity selector
        hapticsSwitch = PurpleToggleSwitch(context).apply {
            setChecked(Theme.hapticsEnabled, animate = false)
            onCheckedChange = { checked ->
                currentHapticsEnabled = checked
                updateHapticsRowLayout(checked)
                onHapticsChanged?.invoke(checked)
            }
        }
        hapticsRow = makeToggleRow(
            "Vibración háptica",
            "Respuesta táctil al pulsar teclas y controles",
            hapticsSwitch
        )
        body.addView(
            hapticsRow,
            LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = dpInt(if (Theme.hapticsEnabled) 6f else 12f)
            }
        )

        hapticStrengthRow = makePillRow().apply {
            visibility = if (Theme.hapticsEnabled) VISIBLE else GONE
        }
        val allStrengths = HapticStrength.entries
        for (i in allStrengths.indices) {
            val s = allStrengths[i]
            val pill = makeSegmentPill(s.labelEs, compact = true, fireHaptic = false) {
                currentHapticStrength = s
                for ((st, p) in hapticStrengthPills) {
                    stylePill(p, st == s)
                }
                onHapticStrengthChanged?.invoke(s)
                Theme.performHaptic(hapticStrengthRow, HapticFeedbackConstants.KEYBOARD_TAP)
            }
            hapticStrengthPills[s] = pill
            hapticStrengthRow.addView(pill, segmentParams(marginEnd = if (i < allStrengths.lastIndex) dpInt(6f) else 0))
        }
        body.addView(hapticStrengthRow, rowParams())

        // 3. Decimal Separator
        body.addView(makeSectionLabel("Separador decimal"))
        val decRow = makePillRow()
        dotPill = makeSegmentPill("Punto (3.14)") { onDecimalSeparatorChanged?.invoke(".") }
        commaPill = makeSegmentPill("Coma (3,14)") { onDecimalSeparatorChanged?.invoke(",") }
        decRow.addView(dotPill, segmentParams(marginEnd = dpInt(8f)))
        decRow.addView(commaPill, segmentParams())
        body.addView(decRow, rowParams())

        // 3b. Thousands grouping toggle
        thousandsSwitch = PurpleToggleSwitch(context).apply {
            setChecked(Theme.thousandsGroupingEnabled, animate = false)
            onCheckedChange = { checked ->
                currentThousandsGrouping = checked
                onThousandsGroupingChanged?.invoke(checked)
            }
        }
        body.addView(
            makeToggleRow(
                "Separador de millares",
                "Separa miles con un espacio fino desde 4 cifras",
                thousandsSwitch
            ),
            rowParams()
        )

        // 4. Prefer Decimals toggle
        preferDecimalsSwitch = PurpleToggleSwitch(context).apply {
            onCheckedChange = { checked -> onPreferDecimalsChanged?.invoke(checked) }
        }
        body.addView(
            makeToggleRow(
                "Preferir números decimales",
                "Muestra decimales por defecto en lugar de fracciones, raíces y múltiplos de π",
                preferDecimalsSwitch
            ),
            rowParams()
        )

        // 4b. Allow radicals in denominator toggle
        allowDenomRadicalsSwitch = PurpleToggleSwitch(context).apply {
            onCheckedChange = { checked -> onAllowDenomRadicalsChanged?.invoke(checked) }
        }
        body.addView(
            makeToggleRow(
                "Raíces en el denominador",
                "Simplifica manteniendo raíces en el denominador (ej. 400/√3)",
                allowDenomRadicalsSwitch
            ),
            rowParams()
        )

        // 5. Quick Angle Mode pills
        body.addView(makeSectionLabel("Unidad de ángulo"))
        val angleRow = makePillRow()
        degPill = makeSegmentPill("Deg") { onAngleModeChanged?.invoke("Deg") }
        radPill = makeSegmentPill("Rad") { onAngleModeChanged?.invoke("Rad") }
        graPill = makeSegmentPill("Gra") { onAngleModeChanged?.invoke("Gra") }
        angleRow.addView(degPill, segmentParams(marginEnd = dpInt(6f)))
        angleRow.addView(radPill, segmentParams(marginEnd = dpInt(6f)))
        angleRow.addView(graPill, segmentParams())
        body.addView(angleRow, rowParams())

        // 6. Quick Calculation Mode pills
        body.addView(makeSectionLabel("Modo de cálculo"))
        val modeRow = makePillRow()
        compPill = makeSegmentPill("COMP (Real)") { onCalcModeChanged?.invoke("COMP") }
        cmplxPill = makeSegmentPill("CMPLX (Complejos)") { onCalcModeChanged?.invoke("CMPLX") }
        modeRow.addView(compPill, segmentParams(marginEnd = dpInt(8f)))
        modeRow.addView(cmplxPill, segmentParams())
        body.addView(modeRow, rowParams())

        // 7. Clear Spanish Rounding Mode pills + dynamic explanation & example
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
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.8f)
            setLineSpacing(dp(1.5f), 1f)
            setPadding(dpInt(11f), dpInt(8f), dpInt(11f), dpInt(8f))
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

        // 8. Replay interactive gesture tutorial row
        body.addView(buildTutorialRow(), LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(10f)
        })

        // 9. About CalculaR card (version read dynamically)
        body.addView(buildAboutCard(), LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            topMargin = dpInt(2f)
            bottomMargin = dpInt(6f)
        })

        val initialMaxH = (context.resources.displayMetrics.heightPixels * 0.72f).toInt()
        scrollView = MaxHeightScrollView(context, initialMaxH).apply {
            isVerticalScrollBarEnabled = false
            overScrollMode = OVER_SCROLL_NEVER
            addView(body, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }
        panel.addView(scrollView, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))

        applyThemeNow()
    }

    override fun onViewportChanged(w: Int, h: Int, bottomInsetPx: Int) {
        val ratio = if (w > h && w > 0) 0.74f else 0.72f
        scrollView.maxHeightPx = computeDynamicScrollMaxHeight(h, bottomInsetPx, 120f, ratio)
    }

    override fun onApplyTheme() {
        titleTv.setTextColor(Theme.TEXT_PRIMARY)
        closeBtn.applyTheme(Theme.TEXT_SECONDARY)

        for (lbl in sectionLabels) {
            lbl.setTextColor(Theme.TEXT_SECONDARY)
        }
        for (card in toggleCardViews) {
            card.background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(13f), dpInt(1f), Theme.CARD_BORDER)
        }
        for (tv in toggleTitleViews) {
            tv.setTextColor(Theme.TEXT_PRIMARY)
        }
        for (tv in toggleSubViews) {
            tv.setTextColor(Theme.TEXT_MUTED)
        }
        hapticsSwitch.invalidate()
        thousandsSwitch.invalidate()
        preferDecimalsSwitch.invalidate()
        allowDenomRadicalsSwitch.invalidate()

        roundingDescText.setTextColor(Theme.TEXT_SECONDARY)
        roundingDescText.background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(10f), dpInt(1f), Theme.CARD_BORDER)

        tutorialRow.background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(13f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
        tutorialTitleTv.setTextColor(Theme.TEXT_PRIMARY)
        tutorialSubTv.setTextColor(Theme.TEXT_MUTED)
        tutorialBadgeTv.setTextColor(Theme.ACCENT_PURPLE)
        tutorialBadgeTv.background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(9f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)

        aboutCard.background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(14f), dpInt(1f), Theme.CARD_BORDER)
        aboutTitleTv.setTextColor(Theme.ACCENT_PURPLE)
        aboutDescTv.setTextColor(Theme.TEXT_SECONDARY)
        for (lnk in linkButtons) {
            lnk.setTextColor(Theme.ACCENT_PURPLE)
        }
        for (dot in linkDots) {
            dot.setTextColor(Theme.TEXT_MUTED)
        }

        updatePreferences(
            currentThemeSelection,
            currentHapticsEnabled,
            currentHapticStrength,
            currentThousandsGrouping
        )
        updateIndicators(currentIndicators)
    }

    private fun updateHapticsRowLayout(enabled: Boolean) {
        hapticStrengthRow.visibility = if (enabled) VISIBLE else GONE
        (hapticsRow.layoutParams as? LinearLayout.LayoutParams)?.let { lp ->
            val targetBottom = dpInt(if (enabled) 6f else 12f)
            if (lp.bottomMargin != targetBottom) {
                lp.bottomMargin = targetBottom
                hapticsRow.layoutParams = lp
            }
        }
    }

    fun updatePreferences(
        theme: AppTheme,
        hapticsEnabled: Boolean,
        hapticStrength: HapticStrength = Theme.hapticStrength,
        thousandsGrouping: Boolean = Theme.thousandsGroupingEnabled
    ) {
        currentThemeSelection = theme
        currentHapticsEnabled = hapticsEnabled
        currentHapticStrength = hapticStrength
        currentThousandsGrouping = thousandsGrouping
        for ((t, pill) in themePills) {
            stylePill(pill, t == theme)
        }
        hapticsSwitch.setChecked(hapticsEnabled, animate = false)
        updateHapticsRowLayout(hapticsEnabled)
        for ((s, pill) in hapticStrengthPills) {
            stylePill(pill, s == hapticStrength)
        }
        thousandsSwitch.setChecked(thousandsGrouping, animate = false)
    }

    fun updateIndicators(ind: Indicators) {
        currentIndicators = ind
        stylePill(dotPill, ind.decimalSeparator == ".")
        stylePill(commaPill, ind.decimalSeparator == ",")
        preferDecimalsSwitch.setChecked(ind.preferDecimals, animate = false)
        allowDenomRadicalsSwitch.setChecked(ind.allowDenomRadicals, animate = false)

        stylePill(degPill, ind.angleMode == "Deg")
        stylePill(radPill, ind.angleMode == "Rad")
        stylePill(graPill, ind.angleMode == "Gra")

        stylePill(compPill, !ind.cmplx)
        stylePill(cmplxPill, ind.cmplx, accentColor = Theme.CMPLX_CYAN, activeBg = Theme.CMPLX_BG, activeBorder = Theme.CMPLX_BORDER)

        val isFix = ind.isFix
        val sep = ind.decimalSeparator
        stylePill(autoPill, ind.roundingMode == "Norm_2")
        stylePill(sciPill, ind.roundingMode == "Norm_1")
        val fixDigits = if (isFix) {
            if (ind.fixDigits in 0..9) ind.fixDigits else ind.roundingMode.removePrefix("Fix_").toIntOrNull() ?: 2
        } else {
            -1
        }
        fixPill.text = if (isFix) "Fijo $fixDigits" else "Fijo"
        stylePill(fixPill, isFix)

        roundingDescText.text = ind.roundingPreview.ifEmpty {
            when {
                ind.roundingMode == "Norm_2" ->
                    "Automático (Norm 2): muestra decimales normales hasta 10⁻⁹ y solo usa ×10ⁿ en números extremos.\nEj: 0${sep}005 → 0${sep}005"
                ind.roundingMode == "Norm_1" ->
                    "Científico pronto (Norm 1): pasa a notación científica cuando el número es menor que 0${sep}01.\nEj: 0${sep}005 → 5×10⁻³"
                else -> {
                    val samplePi = String.format(Locale.US, "%.${fixDigits.coerceIn(0, 9)}f", Math.PI).replace(".", sep)
                    "Decimales fijos (Fix $fixDigits): redondea siempre a $fixDigits decimales.\nEj: π → $samplePi"
                }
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
        tutorialRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dpInt(13f), dpInt(11f), dpInt(13f), dpInt(11f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                close()
                onReplayTutorial?.invoke()
            }
        }

        val textCol = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
        tutorialTitleTv = TextView(context).apply {
            text = "Tutorial interactivo de gestos"
            typeface = AppFonts.sansSemiBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
        }
        tutorialSubTv = TextView(context).apply {
            text = "Guía interactiva paso a paso de gestos, exactos, STO → y f(x)"
            typeface = AppFonts.sansRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.2f)
        }
        textCol.addView(tutorialTitleTv)
        textCol.addView(tutorialSubTv, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            topMargin = dpInt(2f)
        })

        tutorialBadgeTv = TextView(context).apply {
            text = "Ver"
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            setPadding(dpInt(12f), dpInt(6f), dpInt(12f), dpInt(6f))
        }

        tutorialRow.addView(textCol, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dpInt(12f)
        })
        tutorialRow.addView(tutorialBadgeTv, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        return tutorialRow
    }

    private fun makeSectionLabel(text: String): TextView = TextView(context).apply {
        this.text = text
        typeface = AppFonts.sansSemiBold
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
        setPadding(dpInt(2f), dpInt(2f), 0, dpInt(6f))
        sectionLabels.add(this)
    }

    private fun makePillRow(): LinearLayout = LinearLayout(context).apply {
        orientation = LinearLayout.HORIZONTAL
    }

    private fun makeSegmentPill(
        label: String,
        compact: Boolean = false,
        fireHaptic: Boolean = true,
        onClick: () -> Unit
    ): TextView =
        TextView(context).apply {
            text = label
            typeface = AppFonts.sansSemiBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, if (compact) 11.5f else 12.5f)
            gravity = Gravity.CENTER
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            setPadding(dpInt(if (compact) 2f else 6f), dpInt(if (compact) 6.5f else 9f), dpInt(if (compact) 2f else 6f), dpInt(if (compact) 6.5f else 9f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                if (fireHaptic) {
                    Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                }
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
            setPadding(dpInt(13f), dpInt(11f), dpInt(13f), dpInt(11f))
            isClickable = true
            setOnClickListener { toggle.performClick() }
        }
        toggleCardViews.add(row)

        val textCol = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
        val titleTv = TextView(context).apply {
            text = title
            typeface = AppFonts.sansSemiBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
        }
        toggleTitleViews.add(titleTv)
        val subTv = TextView(context).apply {
            text = subtitle
            typeface = AppFonts.sansRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
        }
        toggleSubViews.add(subTv)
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

    @Suppress("DEPRECATION")
    private fun resolveVersionName(): String {
        return try {
            val pm = context.packageManager
            val info = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                pm.getPackageInfo(context.packageName, android.content.pm.PackageManager.PackageInfoFlags.of(0))
            } else {
                pm.getPackageInfo(context.packageName, 0)
            }
            info.versionName?.takeIf { it.isNotBlank() } ?: "3.3.3"
        } catch (_: Exception) {
            "3.3.3"
        }
    }

    private fun buildAboutCard(): View {
        aboutCard = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dpInt(14f), dpInt(13f), dpInt(14f), dpInt(13f))
        }

        val ver = resolveVersionName()
        aboutTitleTv = TextView(context).apply {
            text = "Acerca de CalculaR v$ver"
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
        }
        aboutDescTv = TextView(context).apply {
            text = "Motor matemático nativo en Rust + interfaz táctil Kotlin a 120 Hz. " +
                "Evaluación simbólica exacta (fracciones, radicales, π y trigonometría notable), " +
                "FACT, complejos polares/rectangulares, ecuaciones, sistemas, trazado f(x), " +
                "variables rápidas STO →, deshacer, LaTeX/Typst y 40 constantes CODATA. " +
                "Basada en Schulrechner (GPL-3.0). 100% sin conexión."
            typeface = AppFonts.sansRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            setLineSpacing(dp(2f), 1f)
        }

        val linksRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        linksRow.addView(makeLinkButton("GitHub", "https://github.com/HiZaren/CalculaR"))
        linksRow.addView(makeLinkDot())
        linksRow.addView(makeLinkButton("Schulrechner", "https://github.com/CardiJey/schulrechner"))
        linksRow.addView(makeLinkDot())
        linksRow.addView(makeLinkButton("F-Droid", "https://f-droid.org/packages/io.cardijey.schulrechner/"))
        linksRow.addView(makeLinkDot())
        linksRow.addView(makeLinkButton("GPL-3.0", "https://github.com/CardiJey/schulrechner/blob/main/LICENSE"))

        val linksScroll = HorizontalScrollView(context).apply {
            isHorizontalScrollBarEnabled = false
            overScrollMode = OVER_SCROLL_NEVER
            addView(linksRow, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        }

        aboutCard.addView(aboutTitleTv)
        aboutCard.addView(aboutDescTv, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            topMargin = dpInt(5f)
            bottomMargin = dpInt(9f)
        })
        aboutCard.addView(linksScroll, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        return aboutCard
    }

    private fun makeLinkButton(label: String, url: String): TextView = TextView(context).apply {
        text = label
        typeface = AppFonts.sansSemiBold
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
        setPadding(dpInt(2f), dpInt(4f), dpInt(2f), dpInt(4f))
        isClickable = true
        setOnClickListener {
            Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
            onOpenUrl?.invoke(url)
        }
        linkButtons.add(this)
    }

    private fun makeLinkDot(): TextView = TextView(context).apply {
        text = "  ·  "
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
        linkDots.add(this)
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
    private val titleTv: TextView
    private val closeBtn: VectorIconButton
    private val optionRows = ArrayList<LinearLayout>(3)
    private val optionTitles = ArrayList<TextView>(3)
    private val optionSubtitles = ArrayList<TextView>(3)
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
        }

        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        titleTv = TextView(context).apply {
            text = "Copiar como…"
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
        }
        closeBtn = VectorIconButton(context, VectorIconButton.IconKind.CLOSE, Theme.TEXT_SECONDARY).apply {
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                close()
            }
        }
        header.addView(titleTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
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

        applyTheme()
    }

    fun applyTheme() {
        backdrop.setBackgroundColor(Theme.BACKDROP)
        card.background = Theme.roundedDrawable(Theme.SHEET_BG, dp(20f), dpInt(1.2f), Theme.ACCENT_PURPLE_BORDER)
        titleTv.setTextColor(Theme.TEXT_PRIMARY)
        closeBtn.applyTheme(Theme.TEXT_SECONDARY)
        for (row in optionRows) {
            row.background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(12f), dpInt(1f), Theme.CARD_BORDER)
        }
        for (tv in optionTitles) {
            tv.setTextColor(Theme.TEXT_PRIMARY)
        }
        for (tv in optionSubtitles) {
            tv.setTextColor(Theme.TEXT_MUTED)
        }
        plainPreview.setTextColor(Theme.ACCENT_PURPLE)
        latexPreview.setTextColor(Theme.ACCENT_PURPLE)
        typstPreview.setTextColor(Theme.ACCENT_PURPLE)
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
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
        maxLines = 6
        ellipsize = TextUtils.TruncateAt.END
    }

    private fun makeOptionRow(label: String, subtitle: String, preview: TextView, onClick: () -> Unit): View {
        val row = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dpInt(13f), dpInt(10f), dpInt(13f), dpInt(10f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                onClick()
            }
        }
        optionRows.add(row)
        val top = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val labelTv = TextView(context).apply {
            text = label
            typeface = AppFonts.sansSemiBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
        }
        optionTitles.add(labelTv)
        val subTv = TextView(context).apply {
            text = subtitle
            typeface = AppFonts.sansRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f)
        }
        optionSubtitles.add(subTv)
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

/**
 * Compact 2×4 variable picker overlay triggered by long-pressing `→ Ans` on equation
 * or system solutions so the user can save a specific root straight into `A–F, x, y`.
 */
class StoreVarOverlayView(context: Context) : FrameLayout(context) {

    var isOpen: Boolean = false
        private set

    private val density = context.resources.displayMetrics.density
    private fun dp(v: Float): Float = v * density
    private fun dpInt(v: Float): Int = (v * density).toInt()

    private val backdrop: View
    private val card: LinearLayout
    private val titleTv: TextView
    private val closeBtn: VectorIconButton
    private val cellCards = ArrayList<LinearLayout>(8)
    private val cellNames = ArrayList<TextView>(8)
    private val cellValues = ArrayList<TextView>(8)
    private val varSlots = listOf(
        "A" to "A", "B" to "B", "C" to "C", "D" to "D",
        "E" to "E", "F" to "F", "X" to "x", "Y" to "y"
    )
    private var onPickCallback: ((String) -> Unit)? = null

    init {
        visibility = GONE
        isClickable = true
        isFocusable = true

        backdrop = View(context).apply {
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
        }

        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        titleTv = TextView(context).apply {
            text = "Guardar en…"
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
        }
        closeBtn = VectorIconButton(context, VectorIconButton.IconKind.CLOSE, Theme.TEXT_SECONDARY).apply {
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                close()
            }
        }
        header.addView(titleTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        header.addView(closeBtn, LinearLayout.LayoutParams(dpInt(30f), dpInt(30f)))
        card.addView(header, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(12f)
        })

        val gap = dpInt(7f)
        for (rowIdx in 0..1) {
            val row = LinearLayout(context).apply {
                orientation = LinearLayout.HORIZONTAL
            }
            for (colIdx in 0..3) {
                val (engineName, dispLabel) = varSlots[rowIdx * 4 + colIdx]
                val cell = LinearLayout(context).apply {
                    orientation = LinearLayout.VERTICAL
                    gravity = Gravity.CENTER
                    setPadding(dpInt(6f), dpInt(10f), dpInt(6f), dpInt(10f))
                    isClickable = true
                    isFocusable = true
                    setOnClickListener {
                        Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                        val cb = onPickCallback
                        close()
                        cb?.invoke(engineName)
                    }
                }
                val nameTv = TextView(context).apply {
                    text = dispLabel
                    typeface = if (engineName == "X" || engineName == "Y") AppFonts.monoItalic else AppFonts.monoBold
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
                    gravity = Gravity.CENTER
                }
                val valTv = TextView(context).apply {
                    text = "0"
                    typeface = AppFonts.monoRegular
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f)
                    gravity = Gravity.CENTER
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                }
                cell.addView(nameTv)
                cell.addView(valTv, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                    topMargin = dpInt(2f)
                })
                cellCards.add(cell)
                cellNames.add(nameTv)
                cellValues.add(valTv)
                row.addView(cell, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
                    if (colIdx < 3) rightMargin = gap
                })
            }
            card.addView(row, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                if (rowIdx == 0) bottomMargin = gap
            })
        }

        addView(
            card,
            LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT, Gravity.CENTER).apply {
                leftMargin = dpInt(22f)
                rightMargin = dpInt(22f)
            }
        )

        applyTheme()
    }

    fun applyTheme() {
        backdrop.setBackgroundColor(Theme.BACKDROP)
        card.background = Theme.roundedDrawable(Theme.SHEET_BG, dp(20f), dpInt(1.2f), Theme.SHIFT_BORDER)
        titleTv.setTextColor(Theme.TEXT_PRIMARY)
        closeBtn.applyTheme(Theme.TEXT_SECONDARY)
        for (i in cellCards.indices) {
            cellCards[i].background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(12f), dpInt(1f), Theme.CARD_BORDER)
            cellNames[i].setTextColor(Theme.SHIFT_GOLD)
            cellValues[i].setTextColor(Theme.TEXT_MUTED)
        }
    }

    fun show(label: String, variables: List<VariableItem>, onPick: (String) -> Unit) {
        titleTv.text = "Guardar $label en…"
        onPickCallback = onPick
        val byName = variables.associateBy { it.name }
        for (i in varSlots.indices) {
            val engineName = varSlots[i].first
            val item = byName[engineName]
            val txt: CharSequence = when {
                item == null || (!item.hasValue && !item.isUserDefined) -> "0"
                else -> Theme.formatGroupedCharSequence(item.displayText)
            }
            cellValues[i].text = txt
        }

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
        onPickCallback = null
        backdrop.animate().cancel()
        card.animate().cancel()
        backdrop.animate().alpha(0f).setDuration(120L).start()
        card.animate().alpha(0f).scaleX(0.95f).scaleY(0.95f).setDuration(120L)
            .withEndAction {
                if (!isOpen) visibility = GONE
            }
            .start()
    }
}
