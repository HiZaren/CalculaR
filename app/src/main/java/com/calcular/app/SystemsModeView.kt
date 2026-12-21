package com.calcular.app

import android.content.Context
import android.graphics.Color
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.View
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/**
 * Integrated touch-first Linear & Non-Linear Systems view rendered inside DisplayCardView.
 * Uses compact `MathDisplayView` rows driven by CalculaR's native keypad — zero EditText,
 * zero Android soft keyboard.
 */
class SystemsModeView(context: Context) : LinearLayout(context) {

    var onSelectEq: ((Int) -> Unit)? = null
    var onSetCursor: ((slotId: Int, offset: Int) -> Unit)? = null
    var onRemoveEq: ((Int) -> Unit)? = null
    var onClear: (() -> Unit)? = null
    var onExit: (() -> Unit)? = null
    var onToggleSd: (() -> Unit)? = null
    var onLongPressPaste: ((rawX: Float, rawY: Float) -> Unit)? = null
    var onCopyText: ((String) -> Unit)? = null
    var onLongPressCopy: ((plain: String, latex: String, typst: String) -> Unit)? = null

    private val density = context.resources.displayMetrics.density
    private fun dp(v: Float): Float = v * density
    private fun dpInt(v: Float): Int = (v * density).toInt()

    private val countPill: TextView
    private val eqScroll: ScrollView
    private val eqContainer: LinearLayout
    private val divider: View
    private val resultScroll: ScrollView
    private val resultHeader: LinearLayout
    private val resultBadge: TextView
    private val sdChip: TextView
    private val resultBody: LinearLayout

    private class EqRowHolder(
        val card: LinearLayout,
        val indexBadge: TextView,
        val mathView: MathDisplayView,
        val removeBtn: VectorIconButton
    )

    private val rowHolders = ArrayList<EqRowHolder>(4)
    private var lastRenderedResult: SystemModeResult? = null
    private var lastRenderedExact: Boolean = true
    private var lastHasResultLayout: Boolean? = null

    private val placeholders = arrayOf(
        "Ej: 2x + y = 5",
        "Ej: y = x - 1",
        "Ecuación 3",
        "Ecuación 4"
    )

    init {
        orientation = VERTICAL
        setPadding(dpInt(8f), dpInt(2f), dpInt(8f), dpInt(6f))

        // Header bar: [SISTEMAS] [2 ec.] ... [Limpiar] [Salir]
        val header = LinearLayout(context).apply {
            orientation = HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }

        val badge = TextView(context).apply {
            text = "SISTEMAS"
            typeface = AppFonts.sansBold
            setTextColor(Theme.ACCENT_PURPLE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10f)
            setPadding(dpInt(8f), dpInt(3f), dpInt(8f), dpInt(3f))
            background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(7f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
        }

        countPill = TextView(context).apply {
            text = "2 ec."
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.TEXT_MUTED)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f)
            setPadding(dpInt(6f), 0, 0, 0)
        }

        val clearBtn = makeHeaderChip("Limpiar", Theme.ACTION_TEXT, Theme.ACTION_KEY, Theme.ACTION_KEY_RIM) {
            onClear?.invoke()
        }
        val exitBtn = makeHeaderChip("Salir", Theme.TEXT_SECONDARY, Theme.PILL_IDLE_BG, Theme.PILL_IDLE_BORDER) {
            onExit?.invoke()
        }

        header.addView(badge)
        header.addView(countPill)
        header.addView(View(context), LayoutParams(0, 1, 1f))
        header.addView(clearBtn, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
            rightMargin = dpInt(6f)
        })
        header.addView(exitBtn, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))

        addView(header, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(6f)
        })

        // Scrollable equations list
        eqContainer = LinearLayout(context).apply {
            orientation = VERTICAL
        }
        eqScroll = ScrollView(context).apply {
            isVerticalScrollBarEnabled = true
            overScrollMode = OVER_SCROLL_NEVER
            addView(eqContainer, FrameLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }
        addView(eqScroll, LayoutParams(LayoutParams.MATCH_PARENT, 0, 1.15f))

        // Subtle divider between equations and solution section
        divider = View(context).apply {
            setBackgroundColor(0xFF231D3A.toInt())
            visibility = GONE
        }
        addView(divider, LayoutParams(LayoutParams.MATCH_PARENT, dpInt(1f)).apply {
            topMargin = dpInt(6f)
            bottomMargin = dpInt(5f)
            leftMargin = dpInt(4f)
            rightMargin = dpInt(4f)
        })

        // Solutions section
        resultHeader = LinearLayout(context).apply {
            orientation = HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            visibility = GONE
        }
        resultBadge = TextView(context).apply {
            typeface = AppFonts.sansSemiBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            setPadding(dpInt(8f), dpInt(3f), dpInt(8f), dpInt(3f))
        }
        sdChip = TextView(context).apply {
            text = "S⇔D"
            typeface = AppFonts.sansSemiBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f)
            setPadding(dpInt(9f), dpInt(3f), dpInt(9f), dpInt(3f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                onToggleSd?.invoke()
            }
        }
        resultHeader.addView(resultBadge, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        resultHeader.addView(View(context), LayoutParams(0, 1, 1f))
        resultHeader.addView(sdChip, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        addView(resultHeader, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(4f)
        })

        resultBody = LinearLayout(context).apply {
            orientation = VERTICAL
        }
        resultScroll = ScrollView(context).apply {
            isVerticalScrollBarEnabled = true
            overScrollMode = OVER_SCROLL_NEVER
            visibility = GONE
            addView(resultBody, FrameLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }
        addView(resultScroll, LayoutParams(LayoutParams.MATCH_PARENT, 0, 0.90f))
    }

    fun updateState(sys: SystemModeState) {
        val eqs = sys.equations
        countPill.text = "${eqs.size} ec."

        // Rebuild holders only if equation count changed (preserves blink/scroll smoothness)
        if (rowHolders.size != eqs.size) {
            eqContainer.removeAllViews()
            rowHolders.clear()
            for (i in eqs.indices) {
                val holder = createEquationRow(i)
                rowHolders.add(holder)
                eqContainer.addView(
                    holder.card,
                    LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                        if (i < eqs.lastIndex) bottomMargin = dpInt(5f)
                    }
                )
            }
        }

        val canRemove = eqs.size > 2
        for (i in eqs.indices) {
            val item = eqs[i]
            val holder = rowHolders[i]
            val isActive = i == sys.activeEqIndex

            holder.card.background = Theme.roundedDrawable(
                fillColor = if (isActive) 0xFF1D1733.toInt() else Theme.CARD_ELEVATED,
                radiusPx = dp(11f),
                strokeWidthPx = dpInt(if (isActive) 1.35f else 1f),
                strokeColor = if (isActive) Theme.ACCENT_PURPLE else Theme.CARD_BORDER
            )
            holder.indexBadge.setTextColor(if (isActive) Color.WHITE else Theme.TEXT_SECONDARY)
            holder.indexBadge.background = Theme.roundedDrawable(
                fillColor = if (isActive) Theme.EQUALS_END else Theme.PILL_IDLE_BG,
                radiusPx = dp(7f),
                strokeWidthPx = if (isActive) 0 else dpInt(1f),
                strokeColor = Theme.PILL_IDLE_BORDER
            )
            holder.indexBadge.text = (i + 1).toString()

            holder.mathView.placeholderText = placeholders.getOrElse(i) { "Ecuación ${i + 1}" }
            val eqCursor = if (isActive) {
                CursorState(slotId = sys.cursor.slotId, offset = sys.cursor.offset, visible = true)
            } else {
                CursorState(slotId = item.slot.slotId, offset = 0, visible = false)
            }
            holder.mathView.updateSlot(item.slot, eqCursor)

            holder.removeBtn.visibility = if (canRemove) VISIBLE else GONE
        }

        val hasResult = sys.result.status != "none"
        if (lastHasResultLayout != hasResult) {
            lastHasResultLayout = hasResult
            (eqScroll.layoutParams as? LayoutParams)?.let { lp ->
                lp.weight = if (hasResult) 0.85f else 1.85f
                eqScroll.layoutParams = lp
            }
            (resultScroll.layoutParams as? LayoutParams)?.let { lp ->
                lp.weight = if (hasResult) 1.0f else 0f
                resultScroll.layoutParams = lp
            }
        }

        if (!hasResult) {
            divider.visibility = GONE
            resultHeader.visibility = GONE
            resultScroll.visibility = GONE
            lastRenderedResult = null
            return
        }

        divider.visibility = VISIBLE
        resultHeader.visibility = VISIBLE
        resultScroll.visibility = VISIBLE

        if (lastRenderedResult != sys.result || lastRenderedExact != sys.useExact) {
            lastRenderedResult = sys.result
            lastRenderedExact = sys.useExact
            renderResult(sys.result, sys.useExact)
        }
    }

    private fun createEquationRow(index: Int): EqRowHolder {
        val card = LinearLayout(context).apply {
            orientation = HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dpInt(46f)
            setPadding(dpInt(7f), dpInt(2f), dpInt(6f), dpInt(2f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                onSelectEq?.invoke(index)
            }
        }

        val indexBadge = TextView(context).apply {
            text = (index + 1).toString()
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            gravity = Gravity.CENTER
        }

        val mathView = MathDisplayView(context).apply {
            compactMode = true
            onSetCursor = { slotId, offset ->
                this@SystemsModeView.onSetCursor?.invoke(slotId, offset)
            }
            onLongPressPaste = { rawX, rawY ->
                this@SystemsModeView.onSelectEq?.invoke(index)
                this@SystemsModeView.onLongPressPaste?.invoke(rawX, rawY)
            }
        }

        val removeBtn = VectorIconButton(context, VectorIconButton.IconKind.CLOSE, Theme.TEXT_MUTED).apply {
            drawPillBackground = false
            contentDescription = "Quitar ecuación ${index + 1}"
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                onRemoveEq?.invoke(index)
            }
        }

        card.addView(indexBadge, LayoutParams(dpInt(22f), dpInt(22f)).apply {
            rightMargin = dpInt(4f)
        })
        card.addView(mathView, LayoutParams(0, dpInt(44f), 1f))
        card.addView(removeBtn, LayoutParams(dpInt(28f), dpInt(28f)).apply {
            leftMargin = dpInt(2f)
        })

        return EqRowHolder(card, indexBadge, mathView, removeBtn)
    }

    private fun renderResult(res: SystemModeResult, showExact: Boolean) {
        resultBody.removeAllViews()

        val hasSets = res.sets.isNotEmpty()
        sdChip.visibility = if (hasSets) VISIBLE else GONE
        if (hasSets) {
            sdChip.setTextColor(if (showExact) Theme.ACCENT_PURPLE else Theme.TEXT_SECONDARY)
            sdChip.background = Theme.roundedDrawable(
                fillColor = if (showExact) Theme.ACCENT_PURPLE_SOFT else Theme.PILL_IDLE_BG,
                radiusPx = dp(9f),
                strokeWidthPx = dpInt(1f),
                strokeColor = if (showExact) Theme.ACCENT_PURPLE_BORDER else Theme.PILL_IDLE_BORDER
            )
        }

        val anyComplex = res.sets.any { set -> set.values.any { it.isComplex } }
        when (res.status) {
            "unique", "multiple" -> {
                val badgeText = when {
                    res.message.isNotEmpty() -> res.message
                    res.sets.size == 1 -> "Solución del sistema"
                    else -> "${res.sets.size} soluciones"
                }
                resultBadge.text = badgeText
                resultBadge.setTextColor(if (anyComplex) Theme.CMPLX_CYAN else Theme.ACCENT_PURPLE)
                resultBadge.background = Theme.roundedDrawable(
                    fillColor = if (anyComplex) Theme.CMPLX_BG else Theme.ACCENT_PURPLE_SOFT,
                    radiusPx = dp(7f),
                    strokeWidthPx = dpInt(1f),
                    strokeColor = if (anyComplex) Theme.CMPLX_BORDER else Theme.ACCENT_PURPLE_BORDER
                )

                if (res.sets.size == 1) {
                    val values = res.sets[0].values
                    for (j in values.indices) {
                        resultBody.addView(
                            createSolutionValueRow(values[j], showExact, res.copyLatex, res.copyTypst),
                            LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                                if (j < values.lastIndex) bottomMargin = dpInt(4f)
                            }
                        )
                    }
                } else {
                    for (sIdx in res.sets.indices) {
                        val set = res.sets[sIdx]
                        val groupCard = LinearLayout(context).apply {
                            orientation = VERTICAL
                            setPadding(dpInt(8f), dpInt(6f), dpInt(8f), dpInt(6f))
                            background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(10f), dpInt(1f), Theme.CARD_BORDER)
                        }
                        val setTitle = TextView(context).apply {
                            text = "Solución ${sIdx + 1}"
                            typeface = AppFonts.sansSemiBold
                            setTextColor(Theme.TEXT_MUTED)
                            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f)
                        }
                        groupCard.addView(setTitle, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                            bottomMargin = dpInt(4f)
                        })
                        for (vIdx in set.values.indices) {
                            groupCard.addView(
                                createSolutionValueRow(set.values[vIdx], showExact, res.copyLatex, res.copyTypst, nested = true),
                                LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                                    if (vIdx < set.values.lastIndex) bottomMargin = dpInt(3f)
                                }
                            )
                        }
                        resultBody.addView(
                            groupCard,
                            LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                                if (sIdx < res.sets.lastIndex) bottomMargin = dpInt(5f)
                            }
                        )
                    }
                }
                resultScroll.scrollTo(0, 0)
            }

            "inconsistent" -> {
                val msg = res.message.ifEmpty { "Sin solución" }
                setBadge(msg, Theme.ERROR_TEXT, Theme.ERROR_BG, Theme.ERROR_BORDER)
                val banner = makeBanner(msg, Theme.ERROR_TEXT, Theme.ERROR_BG, Theme.ERROR_BORDER)
                attachBannerLongPress(banner, msg, res.copyLatex, res.copyTypst)
                resultBody.addView(banner)
            }

            "infinite" -> {
                val msg = res.message.ifEmpty { "Infinitas soluciones (sistema indeterminado)" }
                setBadge("Indeterminado", Theme.SHIFT_GOLD, Theme.SHIFT_BG, Theme.SHIFT_BORDER)
                val banner = makeBanner(msg, Theme.SHIFT_GOLD, Theme.SHIFT_BG, Theme.SHIFT_BORDER)
                attachBannerLongPress(banner, msg, res.copyLatex, res.copyTypst)
                resultBody.addView(banner)
            }

            else -> {
                val msg = res.message.ifEmpty { "Error al resolver el sistema" }
                setBadge("Error", Theme.ERROR_TEXT, Theme.ERROR_BG, Theme.ERROR_BORDER)
                resultBody.addView(makeBanner(msg, Theme.ERROR_TEXT, Theme.ERROR_BG, Theme.ERROR_BORDER))
            }
        }
    }

    private fun attachBannerLongPress(banner: View, plain: String, latex: String, typst: String) {
        if (latex.isEmpty() && typst.isEmpty()) return
        banner.isClickable = true
        banner.isLongClickable = true
        banner.setOnLongClickListener {
            performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            onLongPressCopy?.invoke(plain, latex, typst)
            true
        }
    }

    private fun setBadge(text: String, fg: Int, bg: Int, border: Int) {
        resultBadge.text = text
        resultBadge.setTextColor(fg)
        resultBadge.background = Theme.roundedDrawable(bg, dp(7f), dpInt(1f), border)
    }

    private fun createSolutionValueRow(
        sol: SolutionItem,
        showExact: Boolean,
        fullLatex: String,
        fullTypst: String,
        nested: Boolean = false
    ): View {
        val slot = if (showExact && sol.exactSlot.nodes.isNotEmpty()) sol.exactSlot else sol.decimalSlot
        val plain = sol.plain(showExact)
        val latex = fullLatex.ifEmpty { sol.latex(showExact) }
        val typst = fullTypst.ifEmpty { sol.typst(showExact) }

        val row = LinearLayout(context).apply {
            orientation = HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dpInt(if (nested) 6f else 8f), dpInt(if (nested) 4f else 6f), dpInt(8f), dpInt(if (nested) 4f else 6f))
            background = if (nested) {
                Theme.roundedDrawable(0xFF161227.toInt(), dp(8f), dpInt(1f), 0xFF282043.toInt())
            } else {
                Theme.roundedDrawable(
                    Theme.CARD_ELEVATED,
                    dp(10f),
                    dpInt(1f),
                    if (sol.isComplex) Theme.CMPLX_BORDER else Theme.CARD_BORDER
                )
            }
            isClickable = true
            isFocusable = true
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

        val lbl = TextView(context).apply {
            text = "${sol.label} ="
            typeface = AppFonts.monoBold
            setTextColor(if (sol.isComplex) Theme.CMPLX_CYAN else Theme.ACCENT_PURPLE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, if (nested) 13f else 14f)
            setPadding(dpInt(2f), 0, dpInt(8f), 0)
        }

        val mv = MiniMathView(
            context = context,
            textSizeSp = if (nested) 15.5f else 17f,
            textColor = Theme.TEXT_RESULT,
            rightAlign = false
        ).apply {
            setSlot(slot)
            isClickable = true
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

        val scroll = HorizontalScrollView(context).apply {
            isHorizontalScrollBarEnabled = false
            overScrollMode = OVER_SCROLL_NEVER
            addView(mv, FrameLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        }

        val copyChip = TextView(context).apply {
            text = "Copiar"
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.TEXT_MUTED)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10f)
            setPadding(dpInt(7f), dpInt(3f), dpInt(7f), dpInt(3f))
            background = Theme.roundedDrawable(Theme.PILL_IDLE_BG, dp(7f), dpInt(1f), Theme.PILL_IDLE_BORDER)
        }

        row.addView(lbl, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        row.addView(scroll, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dpInt(6f)
        })
        row.addView(copyChip, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        return row
    }

    private fun makeHeaderChip(label: String, textColor: Int, bg: Int, border: Int, onClick: () -> Unit): TextView =
        TextView(context).apply {
            text = label
            typeface = AppFonts.sansSemiBold
            setTextColor(textColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            setPadding(dpInt(9f), dpInt(4f), dpInt(9f), dpInt(4f))
            background = Theme.roundedDrawable(bg, dp(8f), dpInt(1f), border)
            isClickable = true
            isFocusable = true
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                onClick()
            }
        }

    private fun makeBanner(msg: String, fg: Int, bg: Int, border: Int): TextView =
        TextView(context).apply {
            text = msg
            typeface = AppFonts.sansSemiBold
            setTextColor(fg)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            gravity = Gravity.CENTER
            setPadding(dpInt(12f), dpInt(10f), dpInt(12f), dpInt(10f))
            background = Theme.roundedDrawable(bg, dp(10f), dpInt(1f), border)
        }
}
