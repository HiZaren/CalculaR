package com.calcular.app

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.text.InputType
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import java.util.Locale
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

/**
 * Interactive 2D Function Graph & Value Table Bottom Sheet (`f(x)` explorer).
 * Evaluates expressions as `f(x)` curves, and solves equations in `x` to plot vertical
 * solution lines `x = r` (with a 3-column `x | LHS | RHS` value table) asynchronously via `RustEngine.evalTable`.
 */
class GraphTableSheetView(context: Context) : BaseBottomSheet(context) {

    var onRequestEval: ((start: Double, end: Double, step: Double, plotPoints: Int) -> Unit)? = null
    var onCopyText: ((String) -> Unit)? = null

    private enum class Tab { GRAPH, TABLE }
    private var activeTab: Tab = Tab.GRAPH

    private val titleTv: TextView
    private val eqHintBadge: TextView
    private val closeBtn: VectorIconButton
    private val graphTabPill: TextView
    private val tableTabPill: TextView
    private val statusBanner: TextView

    // Graph tab views
    private val graphSection: LinearLayout
    private val legendRow: LinearLayout
    private val legendLhsDot: View
    private val legendLhsTv: TextView
    private val plotView: FunctionPlotView
    private val rangeInfoTv: TextView
    private val traceBtn: TextView
    private val zoomOutBtn: TextView
    private val zoomInBtn: TextView
    private val resetZoomBtn: TextView
    private val rootsLabelTv: TextView

    // Table tab views
    private val tableSection: LinearLayout
    private val startEdit: EditText
    private val endEdit: EditText
    private val stepEdit: EditText
    private val startLabel: TextView
    private val endLabel: TextView
    private val stepLabel: TextView
    private val applyTableBtn: TextView
    private val tableHeaderRow: LinearLayout
    private val tableColX: TextView
    private val tableColY: TextView
    private val tableColY2: TextView
    private val tableScroll: MaxHeightScrollView
    private val tableContainer: LinearLayout

    private var tableStart = -5.0
    private var tableEnd = 5.0
    private var tableStep = 1.0
    private var decimalSeparator = "."
    private var lastResult: TableEvalResult? = null
    private var isLoading = false

    private val panDebounceRunnable = Runnable {
        if (isOpen && activeTab == Tab.GRAPH) {
            requestGraphEval()
        }
    }

    init {
        // Header
        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        titleTv = TextView(context).apply {
            text = "Gráfica y tabla"
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 18.5f)
        }
        eqHintBadge = TextView(context).apply {
            text = "Ecuación"
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10f)
            setPadding(dpInt(7f), dpInt(3f), dpInt(7f), dpInt(3f))
            visibility = GONE
        }
        closeBtn = VectorIconButton(context, VectorIconButton.IconKind.CLOSE, Theme.TEXT_SECONDARY).apply {
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                close()
            }
        }
        header.addView(titleTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        header.addView(eqHintBadge, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
            rightMargin = dpInt(8f)
        })
        header.addView(closeBtn, LinearLayout.LayoutParams(dpInt(32f), dpInt(32f)))
        panel.addView(header, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(10f)
        })

        // Tab switch row
        val tabsRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
        }
        graphTabPill = makeTabPill("Gráfica") { selectTab(Tab.GRAPH) }
        tableTabPill = makeTabPill("Tabla de valores") { selectTab(Tab.TABLE) }
        tabsRow.addView(graphTabPill, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dpInt(6f)
        })
        tabsRow.addView(tableTabPill, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        panel.addView(tabsRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(10f)
        })

        // Status / Error banner
        statusBanner = TextView(context).apply {
            typeface = AppFonts.sansMedium
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            gravity = Gravity.CENTER
            setPadding(dpInt(12f), dpInt(9f), dpInt(12f), dpInt(9f))
            visibility = GONE
        }
        panel.addView(statusBanner, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(8f)
        })

        // 1. GRAPH SECTION
        graphSection = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
        }

        legendRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            visibility = GONE
        }
        legendLhsDot = View(context)
        legendLhsTv = TextView(context).apply {
            typeface = AppFonts.monoMedium
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.2f)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        val dotSize = dpInt(8f)
        legendRow.addView(legendLhsDot, LinearLayout.LayoutParams(dotSize, dotSize).apply {
            rightMargin = dpInt(6f)
        })
        legendRow.addView(legendLhsTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        graphSection.addView(legendRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(6f)
        })

        plotView = FunctionPlotView(context).apply {
            onViewportEdited = {
                updateRangeInfo()
                removeCallbacks(panDebounceRunnable)
                postDelayed(panDebounceRunnable, 130L)
            }
        }
        graphSection.addView(
            plotView,
            LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, dpInt(240f)).apply {
                bottomMargin = dpInt(8f)
            }
        )

        val controlsRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        rangeInfoTv = TextView(context).apply {
            typeface = AppFonts.monoRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.8f)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        traceBtn = makeMiniControlChip("Trazar") {
            plotView.setTraceMode(!plotView.isTraceMode)
            styleTraceButton()
        }
        zoomOutBtn = makeMiniControlChip("−") {
            plotView.zoomBy(1.35)
            updateRangeInfo()
            requestGraphEval()
        }
        zoomInBtn = makeMiniControlChip("+") {
            plotView.zoomBy(1.0 / 1.35)
            updateRangeInfo()
            requestGraphEval()
        }
        resetZoomBtn = makeMiniControlChip("Centrar") {
            plotView.resetViewport()
            updateRangeInfo()
            requestGraphEval()
        }
        controlsRow.addView(rangeInfoTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dpInt(6f)
        })
        controlsRow.addView(traceBtn, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
            rightMargin = dpInt(4f)
        })
        controlsRow.addView(zoomOutBtn, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
            rightMargin = dpInt(4f)
        })
        controlsRow.addView(zoomInBtn, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
            rightMargin = dpInt(4f)
        })
        controlsRow.addView(resetZoomBtn, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        graphSection.addView(controlsRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(4f)
        })

        rootsLabelTv = TextView(context).apply {
            typeface = AppFonts.monoMedium
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.2f)
            maxLines = 2
            ellipsize = TextUtils.TruncateAt.END
            visibility = GONE
        }
        graphSection.addView(rootsLabelTv, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        panel.addView(graphSection, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))

        // 2. TABLE SECTION
        tableSection = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            visibility = GONE
        }

        val inputsRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.BOTTOM
        }
        startLabel = makeInputLabel("Inicio")
        endLabel = makeInputLabel("Fin")
        stepLabel = makeInputLabel("Paso")
        startEdit = makeNumericEdit("-5")
        endEdit = makeNumericEdit("5")
        stepEdit = makeNumericEdit("1")

        applyTableBtn = TextView(context).apply {
            text = "Ir"
            typeface = AppFonts.sansBold
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            gravity = Gravity.CENTER
            setPadding(dpInt(14f), dpInt(9f), dpInt(14f), dpInt(9f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                hideKeyboard()
                applyTableInputsAndEval()
            }
        }
        stepEdit.setOnEditorActionListener { _, actionId, _ ->
            if (actionId == EditorInfo.IME_ACTION_DONE) {
                hideKeyboard()
                applyTableInputsAndEval()
                true
            } else {
                false
            }
        }

        inputsRow.addView(wrapInputCol(startLabel, startEdit), LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dpInt(6f)
        })
        inputsRow.addView(wrapInputCol(endLabel, endEdit), LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dpInt(6f)
        })
        inputsRow.addView(wrapInputCol(stepLabel, stepEdit), LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dpInt(6f)
        })
        inputsRow.addView(applyTableBtn, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        tableSection.addView(inputsRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(10f)
        })

        // Table column header
        tableHeaderRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(dpInt(12f), dpInt(7f), dpInt(12f), dpInt(7f))
        }
        tableColX = TextView(context).apply {
            text = "x"
            typeface = AppFonts.monoBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
        }
        tableColY = TextView(context).apply {
            text = "f(x)"
            typeface = AppFonts.monoBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            gravity = Gravity.END
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        tableColY2 = TextView(context).apply {
            text = "y₂"
            typeface = AppFonts.monoBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            gravity = Gravity.END
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            visibility = GONE
        }
        tableHeaderRow.addView(tableColX, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 0.42f))
        tableHeaderRow.addView(tableColY, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 0.58f))
        tableHeaderRow.addView(tableColY2, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 0.36f))
        tableSection.addView(tableHeaderRow, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(4f)
        })

        tableContainer = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
        }
        val screenH = context.resources.displayMetrics.heightPixels
        tableScroll = MaxHeightScrollView(context, (screenH * 0.40f).toInt()).apply {
            isVerticalScrollBarEnabled = true
            overScrollMode = OVER_SCROLL_NEVER
            addView(tableContainer, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }
        tableSection.addView(tableScroll, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        panel.addView(tableSection, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))

        applyTheme()
        updateRangeInfo()
    }

    override fun onDetachedFromWindow() {
        removeCallbacks(panDebounceRunnable)
        super.onDetachedFromWindow()
    }

    override fun onViewportChanged(w: Int, h: Int, bottomInsetPx: Int) {
        val refH = if (h > 0) h else context.resources.displayMetrics.heightPixels
        val isLandscape = w > h && w > 0
        val plotMax = if (isLandscape) (refH - bottomInsetPx - dpInt(168f)) else (refH * 0.36f).toInt()
        val plotH = plotMax.coerceIn(dpInt(120f), dpInt(275f))
        (plotView.layoutParams as? LinearLayout.LayoutParams)?.let { lp ->
            if (lp.height != plotH) {
                lp.height = plotH
                plotView.layoutParams = lp
            }
        }
        val tableAvail = (refH - bottomInsetPx - dpInt(235f)).coerceAtLeast(dpInt(110f))
        val tableTarget = minOf((refH * if (isLandscape) 0.45f else 0.42f).toInt(), tableAvail)
        tableScroll.maxHeightPx = tableTarget
    }

    override fun applyTheme() {
        super.applyTheme()
        titleTv.setTextColor(Theme.TEXT_PRIMARY)
        eqHintBadge.setTextColor(Theme.ACCENT_PURPLE)
        eqHintBadge.background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(7f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
        closeBtn.applyTheme(Theme.TEXT_SECONDARY)

        styleTabPills()
        legendLhsDot.background = Theme.roundedDrawable(Theme.ACCENT_PURPLE, dp(4f))
        legendLhsTv.setTextColor(Theme.ACCENT_PURPLE)
        plotView.applyTheme()

        rangeInfoTv.setTextColor(Theme.TEXT_MUTED)
        styleTraceButton()
        for (btn in listOf(zoomOutBtn, zoomInBtn, resetZoomBtn)) {
            btn.setTextColor(Theme.TEXT_SECONDARY)
            btn.background = Theme.roundedDrawable(Theme.PILL_IDLE_BG, dp(8f), dpInt(1f), Theme.PILL_IDLE_BORDER)
        }
        rootsLabelTv.setTextColor(Theme.SHIFT_GOLD)

        for (lbl in listOf(startLabel, endLabel, stepLabel)) {
            lbl.setTextColor(Theme.TEXT_MUTED)
        }
        for (ed in listOf(startEdit, endEdit, stepEdit)) {
            ed.setTextColor(Theme.TEXT_PRIMARY)
            ed.setHintTextColor(Theme.TEXT_MUTED)
            ed.background = Theme.roundedDrawable(Theme.INPUT_BG, dp(9f), dpInt(1f), Theme.INPUT_BORDER)
        }
        applyTableBtn.background = Theme.gradientRoundedDrawable(Theme.EQUALS_START, Theme.EQUALS_END, dp(9f))

        tableHeaderRow.background = Theme.roundedDrawable(Theme.PILL_IDLE_BG, dp(9f), dpInt(1f), Theme.PILL_IDLE_BORDER)
        tableColX.setTextColor(Theme.TEXT_SECONDARY)
        tableColY.setTextColor(Theme.ACCENT_PURPLE)
        tableColY2.setTextColor(Theme.CMPLX_CYAN)

        lastResult?.let { renderResult(it, autoFitY = false) }
    }

    private fun styleTraceButton() {
        val active = plotView.isTraceMode
        traceBtn.setTextColor(if (active) Theme.ACCENT_PURPLE else Theme.TEXT_SECONDARY)
        traceBtn.background = Theme.roundedDrawable(
            fillColor = if (active) Theme.ACCENT_PURPLE_SOFT else Theme.PILL_IDLE_BG,
            radiusPx = dp(8f),
            strokeWidthPx = dpInt(1f),
            strokeColor = if (active) Theme.ACCENT_PURPLE_BORDER else Theme.PILL_IDLE_BORDER
        )
    }

    fun openWithSeparator(sep: String) {
        decimalSeparator = sep
        plotView.decimalSeparator = sep
        plotView.resetViewport()
        startEdit.setText(formatInputNum(tableStart))
        endEdit.setText(formatInputNum(tableEnd))
        stepEdit.setText(formatInputNum(tableStep))
        updateRangeInfo()
        open()
        showLoading()
        if (activeTab == Tab.GRAPH) {
            requestGraphEval()
        } else {
            requestTableEval()
        }
    }

    override fun onClosed() {
        removeCallbacks(panDebounceRunnable)
    }

    fun showLoading() {
        isLoading = true
        statusBanner.text = "Evaluando f(x)…"
        statusBanner.setTextColor(Theme.TEXT_SECONDARY)
        statusBanner.background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(10f), dpInt(1f), Theme.CARD_BORDER)
        statusBanner.visibility = VISIBLE
    }

    fun updateResult(result: TableEvalResult, autoFitY: Boolean = true) {
        isLoading = false
        lastResult = result
        renderResult(result, autoFitY = autoFitY)
    }

    private fun renderResult(result: TableEvalResult, autoFitY: Boolean) {
        val showEq = result.ok && result.isEquation
        eqHintBadge.visibility = if (showEq) VISIBLE else GONE
        legendRow.visibility = if (showEq) VISIBLE else GONE
        if (showEq) {
            val lhs = result.lhsLabel.ifEmpty { "LHS" }
            val rhs = result.rhsLabel.ifEmpty { "RHS" }
            legendLhsTv.text = "Rectas solución: $lhs = $rhs"
            tableColY.text = lhs
            tableColY.setTextColor(Theme.ACCENT_PURPLE)
            tableColY2.text = rhs
            tableColY2.setTextColor(Theme.CMPLX_CYAN)
            tableColY2.visibility = VISIBLE
            (tableColX.layoutParams as? LinearLayout.LayoutParams)?.weight = 0.28f
            (tableColY.layoutParams as? LinearLayout.LayoutParams)?.weight = 0.36f
            (tableColY2.layoutParams as? LinearLayout.LayoutParams)?.weight = 0.36f
            tableHeaderRow.requestLayout()
        } else {
            tableColY.text = "f(x)"
            tableColY.setTextColor(Theme.TEXT_SECONDARY)
            tableColY2.visibility = GONE
            (tableColX.layoutParams as? LinearLayout.LayoutParams)?.weight = 0.42f
            (tableColY.layoutParams as? LinearLayout.LayoutParams)?.weight = 0.58f
            tableHeaderRow.requestLayout()
        }

        if (!result.ok) {
            val msg = result.error.ifEmpty { "Escribe una expresión en x (ej. x² − 2) para graficar o tabular." }
            statusBanner.text = msg
            statusBanner.setTextColor(Theme.ERROR_TEXT)
            statusBanner.background = Theme.roundedDrawable(Theme.ERROR_BG, dp(10f), dpInt(1f), Theme.ERROR_BORDER)
            statusBanner.visibility = VISIBLE
            plotView.setData(emptyList(), emptyList(), autoFitY = false)
            rootsLabelTv.visibility = GONE
            tableContainer.removeAllViews()
            return
        }

        plotView.setData(
            points = result.curve,
            newRoots = result.roots,
            autoFitY = autoFitY && !plotView.hasUserAdjustedY,
            newSolutionLines = result.solutionLines,
            isEquation = result.isEquation
        )
        updateRangeInfo()

        if (result.isEquation) {
            if (result.solutionLines.isEmpty()) {
                statusBanner.text = result.solutionNote.ifEmpty { "Sin soluciones reales" }
                statusBanner.setTextColor(Theme.TEXT_SECONDARY)
                statusBanner.background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(10f), dpInt(1f), Theme.CARD_BORDER)
                statusBanner.visibility = VISIBLE
                rootsLabelTv.visibility = GONE
            } else {
                statusBanner.visibility = GONE
                val shown = result.solutionLines.take(6).joinToString("  ·  ") { sol ->
                    sol.label.ifEmpty { formatCompact(sol.x).replace(".", decimalSeparator) }
                }
                val extra = if (result.solutionLines.size > 6) " (+${result.solutionLines.size - 6})" else ""
                rootsLabelTv.text = "Soluciones: x = $shown$extra"
                rootsLabelTv.visibility = VISIBLE
            }
        } else {
            statusBanner.visibility = GONE
            if (result.roots.isNotEmpty()) {
                val formatted = result.roots.take(6).joinToString("  ·  ") { r ->
                    val clean = if (abs(r) < 1e-11) 0.0 else r
                    formatCompact(clean).replace(".", decimalSeparator)
                }
                rootsLabelTv.text = "Raíces visibles: x ≈ $formatted"
                rootsLabelTv.visibility = VISIBLE
            } else {
                rootsLabelTv.visibility = GONE
            }
        }

        renderTableRows(result.table, result.isEquation)
    }

    private fun renderTableRows(rows: List<TableRow>, isEquation: Boolean) {
        tableContainer.removeAllViews()
        if (rows.isEmpty()) {
            val empty = TextView(context).apply {
                text = "Sin puntos en el intervalo."
                typeface = AppFonts.sansRegular
                setTextColor(Theme.TEXT_MUTED)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                gravity = Gravity.CENTER
                setPadding(0, dpInt(20f), 0, dpInt(20f))
            }
            tableContainer.addView(empty, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
            return
        }

        val altBg = Theme.blend(Theme.SHEET_BG, Theme.CARD_ELEVATED, 0.55f)
        for (i in rows.indices) {
            val r = rows[i]
            val isEqMatch = isEquation && r.valid && r.valid2 && abs(r.y - r.y2) < 1e-9
            val rowView = LinearLayout(context).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(dpInt(12f), dpInt(7.5f), dpInt(12f), dpInt(7.5f))
                background = Theme.roundedDrawable(
                    fillColor = if (isEqMatch) Theme.ACCENT_PURPLE_SOFT else if (i % 2 == 0) Theme.CARD_ELEVATED else altBg,
                    radiusPx = dp(8f),
                    strokeWidthPx = if (isEqMatch) dpInt(1f) else 0,
                    strokeColor = if (isEqMatch) Theme.ACCENT_PURPLE_BORDER else Color.TRANSPARENT
                )
                if (!isEquation && r.valid && r.yStr.isNotEmpty()) {
                    isClickable = true
                    isFocusable = true
                    setOnClickListener {
                        Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                        onCopyText?.invoke(r.yStr)
                    }
                }
            }
            val rawX = r.xStr.ifEmpty { formatCompact(r.x).replace(".", decimalSeparator) }
            val xTv = TextView(context).apply {
                text = Theme.formatGroupedCharSequence(rawX)
                typeface = AppFonts.monoMedium
                setTextColor(Theme.TEXT_SECONDARY)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
            }
            val rawY = if (r.valid) r.yStr else (r.yStr.ifEmpty { "Indef." })
            val yTv = TextView(context).apply {
                text = if (r.valid) Theme.formatGroupedCharSequence(rawY) else rawY
                typeface = if (r.valid) AppFonts.monoMedium else AppFonts.sansRegular
                setTextColor(
                    when {
                        !r.valid -> Theme.TEXT_MUTED
                        isEquation -> Theme.ACCENT_PURPLE
                        else -> Theme.TEXT_RESULT
                    }
                )
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                gravity = Gravity.END
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
                if (isEquation && r.valid && r.yStr.isNotEmpty()) {
                    isClickable = true
                    isFocusable = true
                    setOnClickListener {
                        Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                        onCopyText?.invoke(r.yStr)
                    }
                }
            }
            if (isEquation) {
                val rawY2 = if (r.valid2) r.y2Str else (r.y2Str.ifEmpty { "Indef." })
                val y2Tv = TextView(context).apply {
                    text = if (r.valid2) Theme.formatGroupedCharSequence(rawY2) else rawY2
                    typeface = if (r.valid2) AppFonts.monoMedium else AppFonts.sansRegular
                    setTextColor(if (r.valid2) Theme.CMPLX_CYAN else Theme.TEXT_MUTED)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                    gravity = Gravity.END
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                    if (r.valid2 && r.y2Str.isNotEmpty()) {
                        isClickable = true
                        isFocusable = true
                        setOnClickListener {
                            Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                            onCopyText?.invoke(r.y2Str)
                        }
                    }
                }
                rowView.addView(xTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 0.28f))
                rowView.addView(yTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 0.36f))
                rowView.addView(y2Tv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 0.36f))
            } else {
                rowView.addView(xTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 0.42f))
                rowView.addView(yTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 0.58f))
            }
            tableContainer.addView(rowView, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                if (i < rows.lastIndex) bottomMargin = dpInt(3f)
            })
        }
    }

    private fun selectTab(tab: Tab) {
        if (activeTab == tab) return
        activeTab = tab
        hideKeyboard()
        styleTabPills()
        graphSection.visibility = if (tab == Tab.GRAPH) VISIBLE else GONE
        tableSection.visibility = if (tab == Tab.TABLE) VISIBLE else GONE
        if (tab == Tab.TABLE) {
            requestTableEval()
        } else {
            requestGraphEval()
        }
    }

    private fun styleTabPills() {
        stylePill(graphTabPill, activeTab == Tab.GRAPH)
        stylePill(tableTabPill, activeTab == Tab.TABLE)
    }

    private fun stylePill(view: TextView, active: Boolean) {
        view.setTextColor(if (active) Theme.ACCENT_PURPLE else Theme.TEXT_SECONDARY)
        view.background = Theme.roundedDrawable(
            fillColor = if (active) Theme.ACCENT_PURPLE_SOFT else Theme.CARD_ELEVATED,
            radiusPx = dp(10f),
            strokeWidthPx = dpInt(1f),
            strokeColor = if (active) Theme.ACCENT_PURPLE_BORDER else Theme.CARD_BORDER
        )
    }

    private fun applyTableInputsAndEval() {
        val s = parseUserDouble(startEdit.text?.toString())
        val e = parseUserDouble(endEdit.text?.toString())
        val st = parseUserDouble(stepEdit.text?.toString())
        if (s == null || e == null || st == null || st <= 0.0 || e <= s) {
            statusBanner.text = "Intervalo no válido (requiere Inicio < Fin y Paso > 0)."
            statusBanner.setTextColor(Theme.ERROR_TEXT)
            statusBanner.background = Theme.roundedDrawable(Theme.ERROR_BG, dp(10f), dpInt(1f), Theme.ERROR_BORDER)
            statusBanner.visibility = VISIBLE
            return
        }
        tableStart = s
        tableEnd = e
        tableStep = st
        showLoading()
        requestTableEval()
    }

    private fun requestGraphEval() {
        val xMin = plotView.xMin
        val xMax = plotView.xMax
        val step = ((xMax - xMin) / 10.0).coerceAtLeast(1e-6)
        onRequestEval?.invoke(xMin, xMax, step, 280)
    }

    private fun requestTableEval() {
        onRequestEval?.invoke(tableStart, tableEnd, tableStep, 220)
    }

    private fun updateRangeInfo() {
        val xs = formatCompact(plotView.xMin).replace(".", decimalSeparator)
        val xe = formatCompact(plotView.xMax).replace(".", decimalSeparator)
        val ys = formatCompact(plotView.yMin).replace(".", decimalSeparator)
        val ye = formatCompact(plotView.yMax).replace(".", decimalSeparator)
        rangeInfoTv.text = "x: [$xs, $xe]  y: [$ys, $ye]"
    }

    private fun parseUserDouble(raw: String?): Double? {
        if (raw.isNullOrBlank()) return null
        val cleaned = raw.trim().replace(',', '.').replace('−', '-')
        val v = cleaned.toDoubleOrNull() ?: return null
        return if (v.isFinite()) v else null
    }

    private fun formatInputNum(v: Double): String {
        val s = formatCompact(v)
        return s.replace(".", decimalSeparator)
    }

    private fun formatCompact(v: Double): String {
        if (!v.isFinite()) return "0"
        val clean = if (abs(v) < 1e-10) 0.0 else v
        val a = abs(clean)
        return when {
            a == 0.0 -> "0"
            a >= 1e5 || a < 1e-3 -> String.format(Locale.US, "%.2e", clean)
            abs(clean - clean.toLong()) < 1e-9 -> clean.toLong().toString()
            else -> String.format(Locale.US, "%.3f", clean).trimEnd('0').trimEnd('.')
        }
    }

    private fun makeTabPill(label: String, onClick: () -> Unit): TextView = TextView(context).apply {
        text = label
        typeface = AppFonts.sansSemiBold
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
        gravity = Gravity.CENTER
        setPadding(dpInt(8f), dpInt(8f), dpInt(8f), dpInt(8f))
        isClickable = true
        isFocusable = true
        setOnClickListener {
            Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
            onClick()
        }
    }

    private fun makeMiniControlChip(label: String, onClick: () -> Unit): TextView = TextView(context).apply {
        text = label
        typeface = AppFonts.sansSemiBold
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
        gravity = Gravity.CENTER
        minWidth = dpInt(30f)
        setPadding(dpInt(9f), dpInt(5f), dpInt(9f), dpInt(5f))
        isClickable = true
        isFocusable = true
        setOnClickListener {
            Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
            onClick()
        }
    }

    private fun makeInputLabel(text: String): TextView = TextView(context).apply {
        this.text = text
        typeface = AppFonts.sansSemiBold
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
        setPadding(dpInt(2f), 0, 0, dpInt(3f))
    }

    private fun makeNumericEdit(initial: String): EditText = EditText(context).apply {
        setText(initial)
        typeface = AppFonts.monoMedium
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
        isSingleLine = true
        gravity = Gravity.CENTER_HORIZONTAL
        inputType = InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL or InputType.TYPE_NUMBER_FLAG_SIGNED
        imeOptions = EditorInfo.IME_ACTION_DONE
        setPadding(dpInt(8f), dpInt(7f), dpInt(8f), dpInt(7f))
    }

    private fun wrapInputCol(label: TextView, edit: EditText): LinearLayout = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        addView(label, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        addView(edit, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
    }
}

/**
 * Hardware-accelerated native Canvas 2D function plotter with smooth curve segmentation
 * across discontinuities, nice-step grid & axes ticks, highlighted root dots, single-finger
 * pan, and two-finger pinch zoom.
 */
private class FunctionPlotView(context: Context) : View(context) {

    var onViewportEdited: (() -> Unit)? = null
    var decimalSeparator: String = "."

    var xMin: Double = -5.0
        private set
    var xMax: Double = 5.0
        private set
    var yMin: Double = -5.0
        private set
    var yMax: Double = 5.0
        private set
    var hasUserAdjustedY: Boolean = false
        private set

    private var curvePoints: List<PlotPoint> = emptyList()
    private var roots: List<Double> = emptyList()
    private var solutionLines: List<SolutionLine> = emptyList()
    private var isEquationMode: Boolean = false
    private var yIntercept: Pair<Double, Double>? = null
    private var extrema: List<Triple<Double, Double, Boolean>> = emptyList()

    var isTraceMode: Boolean = false
        private set
    private var traceX: Double? = null
    private var traceY: Double? = null
    private var traceSolutionLabel: String? = null
    private var traceSnapLabel: String? = null
    private var lastSnapKey: String? = null

    private val density = context.resources.displayMetrics.density
    private fun dp(v: Float): Float = v * density

    private val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(1f)
    }
    private val gridPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(0.8f)
    }
    private val axisPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(1.35f)
    }
    private val tickTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = AppFonts.monoRegular
        textSize = dp(9.5f)
    }
    private val curvePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(2.3f)
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val solutionLinePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(2.4f)
    }
    private val solutionTagBgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val solutionTagStrokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(1f)
    }
    private val solutionTagTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = AppFonts.monoMedium
        textSize = dp(10f)
        textAlign = Paint.Align.CENTER
    }
    private val rootFillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val rootRingPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(1.5f)
    }
    private val yIntPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val extremaPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val traceLinePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(1.1f)
        pathEffect = DashPathEffect(floatArrayOf(dp(4f), dp(4f)), 0f)
    }
    private val traceDotPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val tracePillBgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val tracePillStrokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(1f)
    }
    private val tracePillTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = AppFonts.monoMedium
        textSize = dp(10.5f)
        textAlign = Paint.Align.CENTER
    }

    private val curvePath = Path()
    private val diamondPath = Path()
    private val boundsRect = RectF()
    private val pillRect = RectF()

    private var lastTouchX = 0f
    private var lastTouchY = 0f
    private var downTouchX = 0f
    private var downTouchY = 0f
    private var totalDragDist = 0f
    private var isDragging = false

    private val scaleDetector = ScaleGestureDetector(
        context,
        object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
            override fun onScale(detector: ScaleGestureDetector): Boolean {
                val factor = detector.scaleFactor
                if (!factor.isFinite() || factor <= 0.1f) return false
                val invScale = (1.0 / factor.toDouble()).coerceIn(0.6, 1.6)
                val fx = if (width > 0) (detector.focusX / width.toFloat()).toDouble().coerceIn(0.0, 1.0) else 0.5
                val fy = if (height > 0) (1.0 - detector.focusY / height.toFloat()).toDouble().coerceIn(0.0, 1.0) else 0.5
                zoomAround(fx, fy, invScale)
                hasUserAdjustedY = true
                invalidate()
                onViewportEdited?.invoke()
                return true
            }
        }
    )

    init {
        applyTheme()
    }

    fun applyTheme() {
        bgPaint.color = Theme.INPUT_BG
        borderPaint.color = Theme.CARD_BORDER
        gridPaint.color = Theme.withAlpha(Theme.DIVIDER, if (Theme.IS_LIGHT) 180 else 210)
        axisPaint.color = Theme.withAlpha(Theme.TEXT_SECONDARY, 175)
        tickTextPaint.color = Theme.TEXT_MUTED
        curvePaint.color = Theme.ACCENT_PURPLE
        solutionLinePaint.color = Theme.ACCENT_PURPLE
        solutionTagBgPaint.color = Theme.withAlpha(Theme.CARD_ELEVATED, 235)
        solutionTagStrokePaint.color = Theme.ACCENT_PURPLE_BORDER
        solutionTagTextPaint.color = Theme.ACCENT_PURPLE
        rootFillPaint.color = Theme.SHIFT_GOLD
        rootRingPaint.color = Theme.INPUT_BG
        yIntPaint.color = Theme.CMPLX_CYAN
        extremaPaint.color = Theme.withAlpha(Theme.ACCENT_PURPLE, 210)
        traceLinePaint.color = Theme.withAlpha(Theme.TEXT_SECONDARY, 185)
        traceDotPaint.color = Theme.TEXT_PRIMARY
        tracePillBgPaint.color = Theme.withAlpha(Theme.CARD_ELEVATED, 238)
        tracePillStrokePaint.color = Theme.ACCENT_PURPLE_BORDER
        tracePillTextPaint.color = Theme.TEXT_PRIMARY
        invalidate()
    }

    fun setTraceMode(enabled: Boolean) {
        if (isTraceMode == enabled) return
        isTraceMode = enabled
        if (!enabled) {
            clearTrace()
        }
        invalidate()
    }

    fun clearTrace() {
        traceX = null
        traceY = null
        traceSolutionLabel = null
        traceSnapLabel = null
        lastSnapKey = null
    }

    fun resetViewport() {
        xMin = -5.0
        xMax = 5.0
        yMin = -5.0
        yMax = 5.0
        hasUserAdjustedY = false
        clearTrace()
        invalidate()
    }

    fun zoomBy(scaleMultiplier: Double) {
        zoomAround(0.5, 0.5, scaleMultiplier)
        hasUserAdjustedY = true
        invalidate()
    }

    private fun zoomAround(normX: Double, normY: Double, scaleMultiplier: Double) {
        val xSpan = (xMax - xMin) * scaleMultiplier
        val ySpan = (yMax - yMin) * scaleMultiplier
        val clampedX = xSpan.coerceIn(1e-4, 1e6)
        val clampedY = ySpan.coerceIn(1e-4, 1e6)
        val focusX = xMin + (xMax - xMin) * normX
        val focusY = yMin + (yMax - yMin) * normY
        xMin = focusX - clampedX * normX
        xMax = focusX + clampedX * (1.0 - normX)
        yMin = focusY - clampedY * normY
        yMax = focusY + clampedY * (1.0 - normY)
    }

    fun setData(
        points: List<PlotPoint>,
        newRoots: List<Double>,
        autoFitY: Boolean,
        newSolutionLines: List<SolutionLine> = emptyList(),
        isEquation: Boolean = false
    ) {
        curvePoints = points
        roots = newRoots
        solutionLines = newSolutionLines
        isEquationMode = isEquation
        if (isEquation) {
            yIntercept = null
            extrema = emptyList()
            if (autoFitY) {
                yMin = -5.0
                yMax = 5.0
                if (newSolutionLines.isNotEmpty()) {
                    val minS = newSolutionLines.minOf { it.x }
                    val maxS = newSolutionLines.maxOf { it.x }
                    if (minS < xMin + 0.5 || maxS > xMax - 0.5) {
                        val loBase = min(minS, 0.0)
                        val hiBase = max(maxS, 0.0)
                        val span = max(hiBase - loBase, 2.0)
                        val pad = max(span * 0.25, 1.5)
                        xMin = loBase - pad
                        xMax = hiBase + pad
                    }
                }
            }
        } else {
            if (autoFitY) {
                autoFitYRange(points)
            }
            recomputeFeatures(points)
        }
        val tx = traceX
        if (tx != null) {
            refreshTraceAtWorldX(tx, allowHaptic = false)
        }
        invalidate()
    }

    private fun recomputeFeatures(points: List<PlotPoint>) {
        yIntercept = null
        val ySpan = (yMax - yMin).coerceAtLeast(1e-9)
        val jumpLim = ySpan * 4.0

        // Y-intercept at x = 0 via linear interpolation across adjacent valid points
        if (points.size >= 2) {
            for (i in 1 until points.size) {
                val a = points[i - 1]
                val b = points[i]
                if (!a.valid || !b.valid || !a.y.isFinite() || !b.y.isFinite()) continue
                if (abs(b.y - a.y) > jumpLim) continue
                if ((a.x <= 0.0 && b.x >= 0.0) || (b.x <= 0.0 && a.x >= 0.0)) {
                    val dx = b.x - a.x
                    val y0 = if (abs(dx) < 1e-12) a.y else a.y + (b.y - a.y) * (-a.x / dx)
                    if (y0.isFinite()) {
                        yIntercept = 0.0 to y0
                        break
                    }
                }
            }
        }

        // Local extrema (max 12), skipping vertical asymptotes/discontinuities
        val found = ArrayList<Triple<Double, Double, Boolean>>(12)
        if (points.size >= 3) {
            for (i in 1 until points.lastIndex) {
                if (found.size >= 12) break
                val p0 = points[i - 1]
                val p1 = points[i]
                val p2 = points[i + 1]
                if (!p0.valid || !p1.valid || !p2.valid) continue
                if (!p0.y.isFinite() || !p1.y.isFinite() || !p2.y.isFinite()) continue
                if (abs(p1.y - p0.y) > jumpLim || abs(p2.y - p1.y) > jumpLim) continue
                val isMax = p1.y > p0.y && p1.y >= p2.y && (p1.y > p0.y + 1e-10 || p1.y > p2.y + 1e-10)
                val isMin = p1.y < p0.y && p1.y <= p2.y && (p1.y < p0.y - 1e-10 || p1.y < p2.y - 1e-10)
                if (isMax || isMin) {
                    found.add(Triple(p1.x, p1.y, isMax))
                }
            }
        }
        extrema = found
    }

    private fun interpolateY(points: List<PlotPoint>, wx: Double): Double? {
        if (points.isEmpty()) return null
        val ySpan = (yMax - yMin).coerceAtLeast(1e-9)
        val jumpLim = ySpan * 3.5
        for (i in 1 until points.size) {
            val a = points[i - 1]
            val b = points[i]
            if (!a.valid || !b.valid || !a.y.isFinite() || !b.y.isFinite()) continue
            if (wx in a.x..b.x || wx in b.x..a.x) {
                if (abs(b.y - a.y) > jumpLim) return null
                val dx = b.x - a.x
                return if (abs(dx) < 1e-12) a.y else a.y + (b.y - a.y) * ((wx - a.x) / dx)
            }
        }
        var best: PlotPoint? = null
        var bestDist = Double.MAX_VALUE
        for (pt in points) {
            if (!pt.valid || !pt.y.isFinite()) continue
            val d = abs(pt.x - wx)
            if (d < bestDist) {
                bestDist = d
                best = pt
            }
        }
        val xSpan = (xMax - xMin).coerceAtLeast(1e-9)
        return if (best != null && bestDist <= xSpan * 0.04) best.y else null
    }

    private fun updateTraceAtScreenX(sx: Float) {
        if (width <= 0 || height <= 0) return
        val w = width.toFloat()
        val xSpan = (xMax - xMin).coerceAtLeast(1e-9)
        val wx = xMin + (sx.coerceIn(0f, w) / w) * xSpan
        refreshTraceAtWorldX(wx, allowHaptic = true)
        invalidate()
    }

    private fun refreshTraceAtWorldX(wx: Double, allowHaptic: Boolean) {
        val w = width.toFloat().coerceAtLeast(1f)
        val xSpan = (xMax - xMin).coerceAtLeast(1e-9)
        fun toSx(x: Double): Float = ((x - xMin) / xSpan * w).toFloat()

        val curSx = toSx(wx)
        if (isEquationMode) {
            var bestDist = dp(18f)
            var snapIdx = -1
            for (i in solutionLines.indices) {
                val sol = solutionLines[i]
                if (!sol.x.isFinite() || sol.x < xMin || sol.x > xMax) continue
                val d = abs(toSx(sol.x) - curSx)
                if (d < bestDist) {
                    bestDist = d
                    snapIdx = i
                }
            }
            if (snapIdx >= 0) {
                val sol = solutionLines[snapIdx]
                val snapKey = "s:$snapIdx"
                traceX = sol.x
                traceY = 0.0
                traceSolutionLabel = sol.label
                traceSnapLabel = "Solución"
                if (allowHaptic && snapKey != lastSnapKey) {
                    Theme.performHaptic(this, HapticFeedbackConstants.CLOCK_TICK)
                }
                lastSnapKey = snapKey
            } else {
                traceX = wx
                traceY = 0.0
                traceSolutionLabel = null
                traceSnapLabel = null
                lastSnapKey = null
            }
            return
        }

        val snapRadius = dp(14f)
        var bestDist = snapRadius
        var snapX: Double? = null
        var snapY: Double? = null
        var snapLabel: String? = null
        var snapKey: String? = null

        val rawY = interpolateY(curvePoints, wx)
        for (i in roots.indices) {
            val r = roots[i]
            if (!r.isFinite() || r < xMin || r > xMax) continue
            val d = abs(toSx(r) - curSx)
            if (d < bestDist) {
                bestDist = d
                snapX = r
                snapY = 0.0
                snapLabel = "Raíz"
                snapKey = "r:$i"
            }
        }
        yIntercept?.let { (ix, iy) ->
            if (ix in xMin..xMax && iy in yMin..yMax) {
                val d = abs(toSx(ix) - curSx)
                if (d < bestDist) {
                    bestDist = d
                    snapX = ix
                    snapY = iy
                    snapLabel = "Eje Y"
                    snapKey = "y0"
                }
            }
        }
        for (i in extrema.indices) {
            val (ex, ey, isMax) = extrema[i]
            if (ex !in xMin..xMax || ey !in yMin..yMax) continue
            val d = abs(toSx(ex) - curSx)
            if (d < bestDist) {
                bestDist = d
                snapX = ex
                snapY = ey
                snapLabel = if (isMax) "Máx" else "Mín"
                snapKey = "e:$i"
            }
        }

        traceSolutionLabel = null
        if (snapX != null && snapY != null) {
            traceX = snapX
            traceY = snapY
            traceSnapLabel = snapLabel
            if (allowHaptic && snapKey != lastSnapKey) {
                Theme.performHaptic(this, HapticFeedbackConstants.CLOCK_TICK)
            }
            lastSnapKey = snapKey
        } else if (rawY != null && rawY.isFinite()) {
            traceX = wx
            traceY = rawY
            traceSnapLabel = null
            lastSnapKey = null
        } else {
            traceX = null
            traceY = null
            traceSnapLabel = null
            lastSnapKey = null
        }
    }

    private fun autoFitYRange(points: List<PlotPoint>) {
        val ys = ArrayList<Double>(points.size)
        for (p in points) {
            if (p.valid && p.y.isFinite() && abs(p.y) < 1e8) {
                ys.add(p.y)
            }
        }
        if (ys.isEmpty()) {
            yMin = -5.0
            yMax = 5.0
            return
        }
        ys.sort()
        // Trim extreme 3% spikes (asymptotes) when choosing default Y window
        val trim = (ys.size * 0.03).toInt().coerceAtMost((ys.size - 1) / 3)
        var lo = ys[trim]
        var hi = ys[ys.lastIndex - trim]
        if (!lo.isFinite() || !hi.isFinite()) {
            yMin = -5.0
            yMax = 5.0
            return
        }
        if (hi - lo < 1e-4) {
            lo -= 2.5
            hi += 2.5
        } else {
            val pad = (hi - lo) * 0.16
            lo -= pad
            hi += pad
        }
        // Include x-axis if it's close by for intuitive framing
        if (lo > 0.0 && lo < (hi - lo) * 0.35) lo = -0.1 * (hi - lo)
        if (hi < 0.0 && -hi < (hi - lo) * 0.35) hi = 0.1 * (hi - lo)
        yMin = lo
        yMax = hi
    }

    private fun drawCurve(
        canvas: Canvas,
        points: List<PlotPoint>,
        paint: Paint,
        w: Float,
        h: Float,
        xSpan: Double,
        ySpan: Double
    ) {
        if (points.isEmpty()) return
        fun toScreenX(x: Double): Float = ((x - xMin) / xSpan * w).toFloat()
        fun toScreenY(y: Double): Float = (h - (y - yMin) / ySpan * h).toFloat()

        curvePath.reset()
        var hasOpenSegment = false
        var prevPoint: PlotPoint? = null
        val jumpThreshold = ySpan * 1.65

        for (pt in points) {
            if (!pt.valid || !pt.x.isFinite() || !pt.y.isFinite()) {
                hasOpenSegment = false
                prevPoint = null
                continue
            }
            val sx = toScreenX(pt.x)
            val sy = toScreenY(pt.y).coerceIn(-h * 2f, h * 3f)
            val prev = prevPoint
            val isDiscontinuity = prev != null && (
                abs(pt.y - prev.y) > jumpThreshold &&
                    ((pt.y > yMax && prev.y < yMin) || (pt.y < yMin && prev.y > yMax) || abs(pt.y - prev.y) > ySpan * 3.5)
                )
            if (!hasOpenSegment || isDiscontinuity) {
                curvePath.moveTo(sx, sy)
                hasOpenSegment = true
            } else {
                curvePath.lineTo(sx, sy)
            }
            prevPoint = pt
        }
        canvas.drawPath(curvePath, paint)
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        parent?.requestDisallowInterceptTouchEvent(true)
        scaleDetector.onTouchEvent(event)

        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                lastTouchX = event.x
                lastTouchY = event.y
                downTouchX = event.x
                downTouchY = event.y
                totalDragDist = 0f
                isDragging = true
                if (isTraceMode && event.pointerCount == 1) {
                    updateTraceAtScreenX(event.x)
                }
                return true
            }

            MotionEvent.ACTION_POINTER_DOWN -> {
                isDragging = false
                return true
            }

            MotionEvent.ACTION_MOVE -> {
                if (!scaleDetector.isInProgress && isDragging && event.pointerCount == 1 && width > 0 && height > 0) {
                    if (isTraceMode) {
                        updateTraceAtScreenX(event.x)
                    } else {
                        val dx = event.x - lastTouchX
                        val dy = event.y - lastTouchY
                        totalDragDist += abs(dx) + abs(dy)
                        lastTouchX = event.x
                        lastTouchY = event.y
                        val shiftX = -(dx.toDouble() / width.toDouble()) * (xMax - xMin)
                        val shiftY = (dy.toDouble() / height.toDouble()) * (yMax - yMin)
                        xMin += shiftX
                        xMax += shiftX
                        yMin += shiftY
                        yMax += shiftY
                        hasUserAdjustedY = true
                        invalidate()
                        onViewportEdited?.invoke()
                    }
                }
                return true
            }

            MotionEvent.ACTION_UP -> {
                if (!isTraceMode && isDragging && totalDragDist < dp(8f) && !scaleDetector.isInProgress) {
                    updateTraceAtScreenX(downTouchX)
                }
                isDragging = false
                return true
            }

            MotionEvent.ACTION_CANCEL -> {
                isDragging = false
                return true
            }
        }
        return true
    }

    override fun onDraw(canvas: Canvas) {
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return

        val radius = dp(13f)
        boundsRect.set(dp(0.6f), dp(0.6f), w - dp(0.6f), h - dp(0.6f))
        canvas.drawRoundRect(boundsRect, radius, radius, bgPaint)

        canvas.save()
        canvas.clipRect(boundsRect)

        val xSpan = (xMax - xMin).coerceAtLeast(1e-9)
        val ySpan = (yMax - yMin).coerceAtLeast(1e-9)
        fun toScreenX(x: Double): Float = ((x - xMin) / xSpan * w).toFloat()
        fun toScreenY(y: Double): Float = (h - (y - yMin) / ySpan * h).toFloat()

        val xStep = niceStep(xSpan / 6.0)
        val yStep = niceStep(ySpan / 5.0)

        // Vertical grid lines
        val firstX = ceil(xMin / xStep) * xStep
        var gx = firstX
        var guard = 0
        while (gx <= xMax + xStep * 0.01 && guard < 40) {
            val sx = toScreenX(gx)
            canvas.drawLine(sx, 0f, sx, h, gridPaint)
            gx += xStep
            guard++
        }

        // Horizontal grid lines
        val firstY = ceil(yMin / yStep) * yStep
        var gy = firstY
        guard = 0
        while (gy <= yMax + yStep * 0.01 && guard < 40) {
            val sy = toScreenY(gy)
            canvas.drawLine(0f, sy, w, sy, gridPaint)
            gy += yStep
            guard++
        }

        // Principal X and Y axes
        val axisY = toScreenY(0.0)
        val axisX = toScreenX(0.0)
        if (axisY in -2f..(h + 2f)) {
            canvas.drawLine(0f, axisY, w, axisY, axisPaint)
        }
        if (axisX in -2f..(w + 2f)) {
            canvas.drawLine(axisX, 0f, axisX, h, axisPaint)
        }

        // Numeric tick labels along axes (clamped to stay visible at viewport edges)
        val xLabelY = when {
            axisY < dp(14f) -> dp(13f)
            axisY > h - dp(16f) -> h - dp(4f)
            else -> axisY + dp(12f)
        }
        tickTextPaint.textAlign = Paint.Align.CENTER
        gx = firstX
        guard = 0
        while (gx <= xMax + xStep * 0.01 && guard < 40) {
            if (abs(gx) > xStep * 0.1) {
                val sx = toScreenX(gx)
                if (sx > dp(16f) && sx < w - dp(16f)) {
                    canvas.drawText(formatTick(gx), sx, xLabelY, tickTextPaint)
                }
            }
            gx += xStep
            guard++
        }

        val yLabelRightSide = axisX < dp(36f)
        val yLabelX = when {
            axisX < dp(4f) -> dp(5f)
            axisX > w - dp(38f) -> w - dp(5f)
            yLabelRightSide -> axisX + dp(5f)
            else -> axisX - dp(5f)
        }
        tickTextPaint.textAlign = if (axisX > w - dp(38f) || !yLabelRightSide) Paint.Align.RIGHT else Paint.Align.LEFT
        gy = firstY
        guard = 0
        while (gy <= yMax + yStep * 0.01 && guard < 40) {
            if (abs(gy) > yStep * 0.1) {
                val sy = toScreenY(gy)
                if (sy > dp(14f) && sy < h - dp(10f)) {
                    canvas.drawText(formatTick(gy), yLabelX, sy + dp(3.5f), tickTextPaint)
                }
            }
            gy += yStep
            guard++
        }

        val tx = traceX
        val ty = traceY

        if (isEquationMode) {
            // Desmos/GeoGebra-style vertical solution lines x = r
            if (solutionLines.isNotEmpty()) {
                val dotR = dp(4.5f)
                val pillH = dp(20f)
                val baseTop = if (tx != null && tx.isFinite()) dp(34f) else dp(10f)
                val rowRight = floatArrayOf(-1e6f, -1e6f)
                val fm = solutionTagTextPaint.fontMetrics

                for (sol in solutionLines) {
                    if (!sol.x.isFinite() || sol.x < xMin || sol.x > xMax) continue
                    val sx = toScreenX(sol.x)
                    canvas.drawLine(sx, 0f, sx, h, solutionLinePaint)
                    if (axisY in -dp(8f)..(h + dp(8f))) {
                        canvas.drawCircle(sx, axisY, dotR + dp(1.2f), rootRingPaint)
                        canvas.drawCircle(sx, axisY, dotR, rootFillPaint)
                    }

                    val tag = "x = ${sol.label.ifEmpty { formatTick(sol.x) }}"
                    val tw = solutionTagTextPaint.measureText(tag)
                    val pillW = min(w - dp(12f), tw + dp(12f))
                    val pillLeft = (sx - pillW * 0.5f).coerceIn(dp(6f), max(dp(6f), w - dp(6f) - pillW))
                    val rowIdx = if (pillLeft >= rowRight[0] + dp(4f)) 0 else if (pillLeft >= rowRight[1] + dp(4f)) 1 else 0
                    rowRight[rowIdx] = pillLeft + pillW
                    val pillTop = baseTop + rowIdx * (pillH + dp(4f))
                    pillRect.set(pillLeft, pillTop, pillLeft + pillW, pillTop + pillH)
                    canvas.drawRoundRect(pillRect, pillH * 0.5f, pillH * 0.5f, solutionTagBgPaint)
                    canvas.drawRoundRect(pillRect, pillH * 0.5f, pillH * 0.5f, solutionTagStrokePaint)
                    val textY = pillRect.centerY() - (fm.ascent + fm.descent) * 0.5f
                    canvas.drawText(tag, pillRect.centerX(), textY, solutionTagTextPaint)
                }
            }

            if (tx != null && tx.isFinite()) {
                val sx = toScreenX(tx)
                if (sx in -2f..(w + 2f)) {
                    canvas.drawLine(sx, 0f, sx, h, traceLinePaint)
                }
                if (traceSnapLabel != null && axisY in -dp(8f)..(h + dp(8f))) {
                    canvas.drawCircle(sx, axisY, dp(6.2f), rootRingPaint)
                    canvas.drawCircle(sx, axisY, dp(4.6f), rootFillPaint)
                }
                val label = if (traceSnapLabel != null) {
                    val xTxt = traceSolutionLabel?.takeIf { it.isNotEmpty() }
                        ?: Theme.formatGroupedNumberString(formatTraceNum(tx))
                    "x = $xTxt · $traceSnapLabel"
                } else {
                    "x = ${Theme.formatGroupedNumberString(formatTraceNum(tx))}"
                }
                val tw = tracePillTextPaint.measureText(label)
                val pillW = min(w - dp(16f), tw + dp(18f))
                val pillH = dp(22f)
                val pillLeft = (w - pillW) * 0.5f
                val pillTop = dp(8f)
                pillRect.set(pillLeft, pillTop, pillLeft + pillW, pillTop + pillH)
                canvas.drawRoundRect(pillRect, pillH * 0.5f, pillH * 0.5f, tracePillBgPaint)
                canvas.drawRoundRect(pillRect, pillH * 0.5f, pillH * 0.5f, tracePillStrokePaint)
                val fm = tracePillTextPaint.fontMetrics
                val textY = pillRect.centerY() - (fm.ascent + fm.descent) * 0.5f
                canvas.drawText(label, pillRect.centerX(), textY, tracePillTextPaint)
            }
        } else {
            // Smooth curve segments breaking cleanly across invalid points and asymptotes
            drawCurve(canvas, curvePoints, curvePaint, w, h, xSpan, ySpan)

            // Subtle local extrema markers (diamonds)
            if (extrema.isNotEmpty()) {
                val d = dp(3.8f)
                for ((ex, ey, _) in extrema) {
                    if (ex !in xMin..xMax || ey !in yMin..yMax) continue
                    val sx = toScreenX(ex)
                    val sy = toScreenY(ey)
                    diamondPath.reset()
                    diamondPath.moveTo(sx, sy - d)
                    diamondPath.lineTo(sx + d, sy)
                    diamondPath.lineTo(sx, sy + d)
                    diamondPath.lineTo(sx - d, sy)
                    diamondPath.close()
                    canvas.drawPath(diamondPath, rootRingPaint)
                    canvas.drawPath(diamondPath, extremaPaint)
                }
            }

            // Subtle Y-intercept marker (sapphire dot)
            yIntercept?.let { (ix, iy) ->
                if (ix in xMin..xMax && iy in yMin..yMax) {
                    val sx = toScreenX(ix)
                    val sy = toScreenY(iy)
                    canvas.drawCircle(sx, sy, dp(4.7f), rootRingPaint)
                    canvas.drawCircle(sx, sy, dp(3.5f), yIntPaint)
                }
            }

            // Highlighted root dots on y = 0
            if (roots.isNotEmpty() && axisY in -dp(8f)..(h + dp(8f))) {
                val dotR = dp(4.3f)
                for (r in roots) {
                    if (!r.isFinite() || r < xMin || r > xMax) continue
                    val sx = toScreenX(r)
                    canvas.drawCircle(sx, axisY, dotR + dp(1.2f), rootRingPaint)
                    canvas.drawCircle(sx, axisY, dotR, rootFillPaint)
                }
            }

            // Trace crosshairs, dot, and top readout pill
            if (tx != null && ty != null && tx.isFinite() && ty.isFinite()) {
                val sx = toScreenX(tx)
                val sy = toScreenY(ty)
                if (sx in -2f..(w + 2f)) {
                    canvas.drawLine(sx, 0f, sx, h, traceLinePaint)
                }
                if (sy in -2f..(h + 2f)) {
                    canvas.drawLine(0f, sy, w, sy, traceLinePaint)
                }
                if (sx in -dp(8f)..(w + dp(8f)) && sy in -dp(8f)..(h + dp(8f))) {
                    canvas.drawCircle(sx, sy, dp(6.2f), rootRingPaint)
                    canvas.drawCircle(sx, sy, dp(4.6f), traceDotPaint)
                }
                val gxStr = Theme.formatGroupedNumberString(formatTraceNum(tx))
                val gyStr = Theme.formatGroupedNumberString(formatTraceNum(ty))
                val snapSuffix = traceSnapLabel?.let { " · $it" } ?: ""
                val label = "x = $gxStr · y = $gyStr$snapSuffix"
                val tw = tracePillTextPaint.measureText(label)
                val pillW = min(w - dp(16f), tw + dp(18f))
                val pillH = dp(22f)
                val pillLeft = (w - pillW) * 0.5f
                val pillTop = dp(8f)
                pillRect.set(pillLeft, pillTop, pillLeft + pillW, pillTop + pillH)
                canvas.drawRoundRect(pillRect, pillH * 0.5f, pillH * 0.5f, tracePillBgPaint)
                canvas.drawRoundRect(pillRect, pillH * 0.5f, pillH * 0.5f, tracePillStrokePaint)
                val fm = tracePillTextPaint.fontMetrics
                val textY = pillRect.centerY() - (fm.ascent + fm.descent) * 0.5f
                canvas.drawText(label, pillRect.centerX(), textY, tracePillTextPaint)
            }
        }

        canvas.restore()
        canvas.drawRoundRect(boundsRect, radius, radius, borderPaint)
    }

    private fun formatTraceNum(v: Double): String {
        val clean = if (abs(v) < 1e-10) 0.0 else v
        val a = abs(clean)
        val raw = when {
            a == 0.0 -> "0"
            a >= 1e5 || a < 1e-3 -> String.format(Locale.US, "%.3e", clean)
            abs(clean - clean.toLong()) < 1e-8 -> clean.toLong().toString()
            else -> String.format(Locale.US, "%.4f", clean).trimEnd('0').trimEnd('.')
        }
        return raw.replace(".", decimalSeparator)
    }

    private fun niceStep(rawStep: Double): Double {
        val safe = max(rawStep, 1e-9)
        val exp = floor(log10(safe))
        val mag = 10.0.pow(exp)
        val norm = safe / mag
        val nice = when {
            norm <= 1.5 -> 1.0
            norm <= 3.0 -> 2.0
            norm <= 7.0 -> 5.0
            else -> 10.0
        }
        return nice * mag
    }

    private fun formatTick(v: Double): String {
        val clean = if (abs(v) < 1e-10) 0.0 else v
        val a = abs(clean)
        val raw = when {
            a == 0.0 -> "0"
            a >= 1e4 || a < 1e-2 -> String.format(Locale.US, "%.1e", clean)
            abs(clean - clean.toLong()) < 1e-7 -> clean.toLong().toString()
            else -> String.format(Locale.US, "%.2f", clean).trimEnd('0').trimEnd('.')
        }
        return raw.replace(".", decimalSeparator)
    }
}
