package com.calcular.app

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.text.InputType
import android.text.TextPaint
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.view.inputmethod.EditorInfo
import android.widget.EditText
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
 * solution lines `x = r` (with a 3-column `x | LHS | RHS` value table) asynchronously via `RustEngine`.
 */
class GraphTableSheetView(context: Context) : BaseBottomSheet(context) {

    var onRequestGraph: ((start: Double, end: Double, plotPoints: Int) -> Unit)? = null
    var onRequestTable: ((
        start: Double,
        end: Double,
        step: Double,
        startExpr: String?,
        endExpr: String?,
        stepExpr: String?
    ) -> Unit)? = null
    var onRequestPoint: ((x: Double, onResult: (PointEvalResult) -> Unit) -> Unit)? = null
        set(value) {
            field = value
            plotView.onRequestPoint = value
        }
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
    private var startExprRaw = "-5"
    private var endExprRaw = "5"
    private var stepExprRaw = "1"
    private var decimalSeparator = "."
    private var lastGraphResult: TableEvalResult? = null
    private var lastTableResult: TableEvalResult? = null
    private class TableRowHolder(
        val rowView: LinearLayout,
        val xTv: TextView,
        val yTv: TextView,
        val y2Tv: TextView,
        var lastIsEq: Boolean? = null
    )
    private val tableRowHolders = ArrayList<TableRowHolder>(32)
    private var emptyTableView: TextView? = null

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
            onAutoWidened = {
                updateRangeInfo()
                removeCallbacks(panDebounceRunnable)
                post(panDebounceRunnable)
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
        startEdit = makeExprEdit(startExprRaw)
        endEdit = makeExprEdit(endExprRaw)
        stepEdit = makeExprEdit(stepExprRaw)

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

        applyThemeNow()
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

    override fun onApplyTheme() {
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

        if (activeTab == Tab.GRAPH) {
            lastGraphResult?.let { renderGraphResult(it, autoFitY = false) }
        } else {
            lastTableResult?.let { renderTableResult(it) }
        }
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
        plotView.resetAutoWiden()
        lastGraphResult = null
        lastTableResult = null
        startEdit.setText(startExprRaw)
        endEdit.setText(endExprRaw)
        stepEdit.setText(stepExprRaw)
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
        statusBanner.text = "Evaluando f(x)…"
        statusBanner.setTextColor(Theme.TEXT_SECONDARY)
        statusBanner.background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(10f), dpInt(1f), Theme.CARD_BORDER)
        statusBanner.visibility = VISIBLE
    }

    fun showError(message: String) {
        statusBanner.text = message.ifEmpty { "Error al evaluar la expresión" }
        statusBanner.setTextColor(Theme.ERROR_TEXT)
        statusBanner.background = Theme.roundedDrawable(Theme.ERROR_BG, dp(10f), dpInt(1f), Theme.ERROR_BORDER)
        statusBanner.visibility = VISIBLE
    }

    fun updateGraphResult(result: TableEvalResult, autoFitY: Boolean = true) {
        lastGraphResult = result
        if (activeTab == Tab.GRAPH) {
            renderGraphResult(result, autoFitY = autoFitY)
        }
    }

    fun updateTableResult(result: TableEvalResult) {
        lastTableResult = result
        if (activeTab == Tab.TABLE) {
            renderTableResult(result)
        }
    }

    private fun renderGraphResult(result: TableEvalResult, autoFitY: Boolean) {
        val showEq = result.ok && result.isEquation
        eqHintBadge.visibility = if (showEq) VISIBLE else GONE
        legendRow.visibility = if (showEq) VISIBLE else GONE
        if (showEq) {
            val lhs = result.lhsLabel.ifEmpty { "LHS" }
            val rhs = result.rhsLabel.ifEmpty { "RHS" }
            legendLhsTv.text = "Rectas solución: $lhs = $rhs"
        }

        if (!result.ok) {
            val msg = result.error.ifEmpty { "Escribe una expresión en x (ej. x² − 2) para graficar o tabular." }
            showError(msg)
            plotView.setData(
                points = emptyList(),
                newRoots = emptyList(),
                autoFitY = false
            )
            rootsLabelTv.visibility = GONE
            return
        }

        val eqKey = if (result.isEquation) "${result.lhsLabel}=${result.rhsLabel}" else null
        plotView.setData(
            points = result.curve,
            newRoots = result.roots,
            autoFitY = autoFitY && !plotView.hasUserAdjustedY,
            newSolutionLines = result.solutionLines,
            isEquation = result.isEquation,
            suggestedYMin = result.suggestedYMin,
            suggestedYMax = result.suggestedYMax,
            newYIntercept = result.yIntercept,
            newExtrema = result.extrema,
            eqKey = eqKey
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
                    sol.label.ifEmpty { formatCompactForSpan(sol.x, plotView.xMax - plotView.xMin).replace(".", decimalSeparator) }
                }
                val extra = if (result.solutionLines.size > 6) " (+${result.solutionLines.size - 6})" else ""
                rootsLabelTv.text = "Soluciones: x = $shown$extra"
                rootsLabelTv.visibility = VISIBLE
            }
        } else {
            statusBanner.visibility = GONE
            if (result.roots.isNotEmpty()) {
                val span = plotView.xMax - plotView.xMin
                val formatted = result.roots.take(6).joinToString("  ·  ") { r ->
                    val clean = if (abs(r) < 1e-12 * max(span, 1.0)) 0.0 else r
                    formatCompactForSpan(clean, span).replace(".", decimalSeparator)
                }
                rootsLabelTv.text = "Raíces visibles: x ≈ $formatted"
                rootsLabelTv.visibility = VISIBLE
            } else {
                rootsLabelTv.visibility = GONE
            }
        }
    }

    private fun renderTableResult(result: TableEvalResult) {
        val showEq = result.ok && result.isEquation
        eqHintBadge.visibility = if (showEq) VISIBLE else GONE
        if (showEq) {
            val lhs = result.lhsLabel.ifEmpty { "LHS" }
            val rhs = result.rhsLabel.ifEmpty { "RHS" }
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
            showError(msg)
            tableContainer.removeAllViews()
            return
        }

        if (result.tableTruncated) {
            statusBanner.text = "Tabla limitada a ${result.table.size} filas"
            statusBanner.setTextColor(Theme.SHIFT_GOLD)
            statusBanner.background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(10f), dpInt(1f), Theme.CARD_BORDER)
            statusBanner.visibility = VISIBLE
        } else {
            statusBanner.visibility = GONE
        }

        renderTableRows(result.table, result.isEquation)
    }

    private fun renderTableRows(rows: List<TableRow>, isEquation: Boolean) {
        if (rows.isEmpty()) {
            for (h in tableRowHolders) {
                h.rowView.visibility = GONE
            }
            val empty = emptyTableView ?: TextView(context).apply {
                text = "Sin puntos en el intervalo."
                typeface = AppFonts.sansRegular
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                gravity = Gravity.CENTER
                setPadding(0, dpInt(20f), 0, dpInt(20f))
                tableContainer.addView(this, 0, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
            }.also { emptyTableView = it }
            empty.setTextColor(Theme.TEXT_MUTED)
            empty.visibility = VISIBLE
            return
        }

        emptyTableView?.visibility = GONE
        val altBg = Theme.blend(Theme.SHEET_BG, Theme.CARD_ELEVATED, 0.55f)
        val rowRadius = dp(8f)
        val eqStroke = dpInt(1f)
        val gapPx = dpInt(3f)
        val span = abs(tableEnd - tableStart)

        for (i in rows.indices) {
            val holder = if (i < tableRowHolders.size) {
                tableRowHolders[i]
            } else {
                val xTv = TextView(context).apply {
                    typeface = AppFonts.monoMedium
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                }
                val yTv = TextView(context).apply {
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                    gravity = Gravity.END
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                }
                val y2Tv = TextView(context).apply {
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                    gravity = Gravity.END
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                }
                val rowView = LinearLayout(context).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                    setPadding(dpInt(12f), dpInt(7.5f), dpInt(12f), dpInt(7.5f))
                    addView(xTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 0.42f))
                    addView(yTv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 0.58f))
                    addView(y2Tv, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 0.36f))
                }
                tableContainer.addView(rowView, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
                TableRowHolder(rowView, xTv, yTv, y2Tv).also { tableRowHolders.add(it) }
            }

            val r = rows[i]
            val isEqMatch = isEquation && r.isEqMatch
            val rowView = holder.rowView
            rowView.visibility = VISIBLE
            val rowLp = rowView.layoutParams as LinearLayout.LayoutParams
            val targetBottom = if (i < rows.lastIndex) gapPx else 0
            if (rowLp.bottomMargin != targetBottom) {
                rowLp.bottomMargin = targetBottom
                rowView.layoutParams = rowLp
            }
            rowView.background = Theme.roundedDrawable(
                fillColor = if (isEqMatch) Theme.ACCENT_PURPLE_SOFT else if (i % 2 == 0) Theme.CARD_ELEVATED else altBg,
                radiusPx = rowRadius,
                strokeWidthPx = if (isEqMatch) eqStroke else 0,
                strokeColor = if (isEqMatch) Theme.ACCENT_PURPLE_BORDER else Color.TRANSPARENT
            )
            if (!isEquation && r.valid && r.yStr.isNotEmpty()) {
                val copyVal = r.yStr
                rowView.isClickable = true
                rowView.isFocusable = true
                rowView.setOnClickListener {
                    Theme.performHaptic(rowView, HapticFeedbackConstants.KEYBOARD_TAP)
                    onCopyText?.invoke(copyVal)
                }
            } else {
                rowView.setOnClickListener(null)
                rowView.isClickable = false
                rowView.isFocusable = false
            }

            val rawX = r.xStr.ifEmpty { formatCompactForSpan(r.x, span).replace(".", decimalSeparator) }
            holder.xTv.text = Theme.formatGroupedCharSequence(rawX)
            holder.xTv.setTextColor(Theme.TEXT_SECONDARY)

            val rawY = if (r.valid) r.yStr else (r.yStr.ifEmpty { "Indef." })
            holder.yTv.text = if (r.valid) Theme.formatGroupedCharSequence(rawY) else rawY
            holder.yTv.typeface = if (r.valid) AppFonts.monoMedium else AppFonts.sansRegular
            holder.yTv.setTextColor(
                when {
                    !r.valid -> Theme.TEXT_MUTED
                    isEquation -> Theme.ACCENT_PURPLE
                    else -> Theme.TEXT_RESULT
                }
            )
            if (isEquation && r.valid && r.yStr.isNotEmpty()) {
                val copyVal = r.yStr
                holder.yTv.isClickable = true
                holder.yTv.isFocusable = true
                holder.yTv.setOnClickListener {
                    Theme.performHaptic(holder.yTv, HapticFeedbackConstants.KEYBOARD_TAP)
                    onCopyText?.invoke(copyVal)
                }
            } else {
                holder.yTv.setOnClickListener(null)
                holder.yTv.isClickable = false
                holder.yTv.isFocusable = false
            }

            if (holder.lastIsEq != isEquation) {
                holder.lastIsEq = isEquation
                val xLp = holder.xTv.layoutParams as LinearLayout.LayoutParams
                val yLp = holder.yTv.layoutParams as LinearLayout.LayoutParams
                if (isEquation) {
                    xLp.weight = 0.28f
                    yLp.weight = 0.36f
                    holder.y2Tv.visibility = VISIBLE
                } else {
                    xLp.weight = 0.42f
                    yLp.weight = 0.58f
                    holder.y2Tv.visibility = GONE
                }
                holder.xTv.layoutParams = xLp
                holder.yTv.layoutParams = yLp
            }

            if (isEquation) {
                val rawY2 = if (r.valid2) r.y2Str else (r.y2Str.ifEmpty { "Indef." })
                holder.y2Tv.text = if (r.valid2) Theme.formatGroupedCharSequence(rawY2) else rawY2
                holder.y2Tv.typeface = if (r.valid2) AppFonts.monoMedium else AppFonts.sansRegular
                holder.y2Tv.setTextColor(if (r.valid2) Theme.CMPLX_CYAN else Theme.TEXT_MUTED)
                if (r.valid2 && r.y2Str.isNotEmpty()) {
                    val copyVal = r.y2Str
                    holder.y2Tv.isClickable = true
                    holder.y2Tv.isFocusable = true
                    holder.y2Tv.setOnClickListener {
                        Theme.performHaptic(holder.y2Tv, HapticFeedbackConstants.KEYBOARD_TAP)
                        onCopyText?.invoke(copyVal)
                    }
                } else {
                    holder.y2Tv.setOnClickListener(null)
                    holder.y2Tv.isClickable = false
                    holder.y2Tv.isFocusable = false
                }
            } else {
                holder.y2Tv.setOnClickListener(null)
                holder.y2Tv.isClickable = false
                holder.y2Tv.isFocusable = false
            }
        }
        for (i in rows.size until tableRowHolders.size) {
            tableRowHolders[i].rowView.visibility = GONE
        }
    }

    private fun selectTab(tab: Tab) {
        if (activeTab == tab) return
        removeCallbacks(panDebounceRunnable)
        activeTab = tab
        hideKeyboard()
        styleTabPills()
        graphSection.visibility = if (tab == Tab.GRAPH) VISIBLE else GONE
        tableSection.visibility = if (tab == Tab.TABLE) VISIBLE else GONE
        if (tab == Tab.TABLE) {
            val cached = lastTableResult
            if (cached != null) {
                renderTableResult(cached)
            } else {
                showLoading()
                requestTableEval()
            }
        } else {
            val cached = lastGraphResult
            if (cached != null) {
                renderGraphResult(cached, autoFitY = false)
            } else {
                showLoading()
                requestGraphEval()
            }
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
        val rawS = startEdit.text?.toString()?.trim().orEmpty()
        val rawE = endEdit.text?.toString()?.trim().orEmpty()
        val rawSt = stepEdit.text?.toString()?.trim().orEmpty()
        if (rawS.isEmpty() || rawE.isEmpty() || rawSt.isEmpty()) {
            showError("Introduce valores o expresiones válidas para Inicio, Fin y Paso.")
            return
        }
        startExprRaw = rawS
        endExprRaw = rawE
        stepExprRaw = rawSt
        parseUserDouble(rawS)?.let { tableStart = it }
        parseUserDouble(rawE)?.let { tableEnd = it }
        parseUserDouble(rawSt)?.let { tableStep = it }
        showLoading()
        requestTableEval()
    }

    private fun requestGraphEval() {
        removeCallbacks(panDebounceRunnable)
        onRequestGraph?.invoke(plotView.xMin, plotView.xMax, 301)
    }

    private fun requestTableEval() {
        removeCallbacks(panDebounceRunnable)
        onRequestTable?.invoke(tableStart, tableEnd, tableStep, startExprRaw, endExprRaw, stepExprRaw)
    }

    private fun updateRangeInfo() {
        val xSpan = abs(plotView.xMax - plotView.xMin)
        val ySpan = abs(plotView.yMax - plotView.yMin)
        val xs = formatCompactForSpan(plotView.xMin, xSpan).replace(".", decimalSeparator)
        val xe = formatCompactForSpan(plotView.xMax, xSpan).replace(".", decimalSeparator)
        val ys = formatCompactForSpan(plotView.yMin, ySpan).replace(".", decimalSeparator)
        val ye = formatCompactForSpan(plotView.yMax, ySpan).replace(".", decimalSeparator)
        rangeInfoTv.text = "x: [$xs, $xe]  y: [$ys, $ye]"
    }

    private fun parseUserDouble(raw: String?): Double? {
        if (raw.isNullOrBlank()) return null
        val cleaned = raw.trim().replace(',', '.').replace('−', '-')
        val v = cleaned.toDoubleOrNull() ?: return null
        return if (v.isFinite()) v else null
    }

    private fun formatCompactForSpan(v: Double, span: Double): String {
        if (!v.isFinite()) return "0"
        val safeSpan = if (span.isFinite() && span > 0.0) span else 1.0
        val clean = if (abs(v) < safeSpan * 1e-12) 0.0 else v
        val a = abs(clean)
        if (a == 0.0) return "0"
        if (a >= 1e5 || a < 1e-3 || safeSpan < 1e-3) {
            val digits = when {
                safeSpan < a * 1e-3 -> 5
                safeSpan < a * 1e-1 -> 4
                else -> 3
            }
            return String.format(Locale.US, "%.${digits}e", clean)
        }
        val decimals = ceil(-log10(max(safeSpan / 20.0, 1e-9))).toInt().coerceIn(0, 6)
        val rounded = String.format(Locale.US, "%.${decimals}f", clean)
        return if (rounded.contains('.')) rounded.trimEnd('0').trimEnd('.') else rounded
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

    private fun makeExprEdit(initial: String): EditText = EditText(context).apply {
        setText(initial)
        typeface = AppFonts.monoMedium
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
        isSingleLine = true
        gravity = Gravity.CENTER_HORIZONTAL
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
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
    var onAutoWidened: (() -> Unit)? = null
    var onRequestPoint: ((Double, (PointEvalResult) -> Unit) -> Unit)? = null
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
    private var yIntercept: YIntercept? = null
    private var extrema: List<GraphExtrema> = emptyList()
    private var lastAutoWidenedEqKey: String? = null

    var isTraceMode: Boolean = false
        private set
    private var traceX: Double? = null
    private var traceY: Double? = null
    private var traceXLabel: String? = null
    private var traceYLabel: String? = null
    private var traceSolutionLabel: String? = null
    private var traceSnapLabel: String? = null
    private val rowRight = FloatArray(2)
    private val scratchFm = Paint.FontMetrics()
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
    private val curveDotPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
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
    private val solutionTagTextPaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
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
    private val tracePillTextPaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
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
        curveDotPaint.color = Theme.ACCENT_PURPLE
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
        traceXLabel = null
        traceYLabel = null
        traceSolutionLabel = null
        traceSnapLabel = null
        lastSnapKey = null
    }

    fun resetAutoWiden() {
        lastAutoWidenedEqKey = null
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
        val clampedX = xSpan.coerceIn(1e-12, 1e12)
        val clampedY = ySpan.coerceIn(1e-12, 1e12)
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
        isEquation: Boolean = false,
        suggestedYMin: Double = -5.0,
        suggestedYMax: Double = 5.0,
        newYIntercept: YIntercept? = null,
        newExtrema: List<GraphExtrema> = emptyList(),
        eqKey: String? = null
    ) {
        curvePoints = points
        roots = newRoots
        solutionLines = newSolutionLines
        isEquationMode = isEquation
        var didWiden = false
        if (isEquation) {
            yIntercept = null
            extrema = emptyList()
            if (autoFitY) {
                yMin = -5.0
                yMax = 5.0
                if (newSolutionLines.isNotEmpty() && eqKey != null && lastAutoWidenedEqKey != eqKey) {
                    val minS = newSolutionLines.minOf { it.x }
                    val maxS = newSolutionLines.maxOf { it.x }
                    if (minS < xMin + 0.5 || maxS > xMax - 0.5) {
                        val loBase = min(minS, 0.0)
                        val hiBase = max(maxS, 0.0)
                        val span = max(hiBase - loBase, 2.0)
                        val pad = max(span * 0.25, 1.5)
                        xMin = loBase - pad
                        xMax = hiBase + pad
                        lastAutoWidenedEqKey = eqKey
                        didWiden = true
                    } else {
                        lastAutoWidenedEqKey = eqKey
                    }
                }
            }
        } else {
            lastAutoWidenedEqKey = null
            if (autoFitY && suggestedYMin.isFinite() && suggestedYMax.isFinite() && suggestedYMax > suggestedYMin) {
                yMin = suggestedYMin
                yMax = suggestedYMax
            }
            yIntercept = newYIntercept
            extrema = newExtrema
        }
        val tx = traceX
        if (tx != null) {
            refreshTraceAtWorldX(tx, allowHaptic = false, queryEngine = false)
        }
        invalidate()
        if (didWiden) {
            onAutoWidened?.invoke()
        }
    }

    private fun interpolateY(points: List<PlotPoint>, wx: Double): Double? {
        if (points.size < 2) return null
        for (i in 1 until points.size) {
            val a = points[i - 1]
            val b = points[i]
            if (!a.valid || !b.valid || b.breakBefore || !a.y.isFinite() || !b.y.isFinite()) continue
            if (wx in a.x..b.x || wx in b.x..a.x) {
                val dx = b.x - a.x
                return if (abs(dx) < 1e-15) a.y else a.y + (b.y - a.y) * ((wx - a.x) / dx)
            }
        }
        return null
    }

    private fun updateTraceAtScreenX(sx: Float) {
        if (width <= 0 || height <= 0) return
        val w = width.toFloat()
        val xSpan = (xMax - xMin).coerceAtLeast(1e-15)
        val wx = xMin + (sx.coerceIn(0f, w) / w) * xSpan
        refreshTraceAtWorldX(wx, allowHaptic = true, queryEngine = true)
        invalidate()
    }

    private fun refreshTraceAtWorldX(wx: Double, allowHaptic: Boolean, queryEngine: Boolean) {
        val w = width.toFloat().coerceAtLeast(1f)
        val xSpan = (xMax - xMin).coerceAtLeast(1e-15)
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
                traceXLabel = null
                traceYLabel = null
                traceSolutionLabel = sol.label
                traceSnapLabel = "Solución"
                if (allowHaptic && snapKey != lastSnapKey) {
                    Theme.performHaptic(this, HapticFeedbackConstants.CLOCK_TICK)
                }
                lastSnapKey = snapKey
            } else {
                traceX = wx
                traceY = 0.0
                traceXLabel = null
                traceYLabel = null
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
        var snapYLabel: String? = null
        var snapLabel: String? = null
        var snapKey: String? = null

        for (i in roots.indices) {
            val r = roots[i]
            if (!r.isFinite() || r < xMin || r > xMax) continue
            val d = abs(toSx(r) - curSx)
            if (d < bestDist) {
                bestDist = d
                snapX = r
                snapY = 0.0
                snapYLabel = "0"
                snapLabel = "Raíz"
                snapKey = "r:$i"
            }
        }
        yIntercept?.let { yi ->
            if (yi.x in xMin..xMax && yi.y in yMin..yMax) {
                val d = abs(toSx(yi.x) - curSx)
                if (d < bestDist) {
                    bestDist = d
                    snapX = yi.x
                    snapY = yi.y
                    snapYLabel = yi.label.takeIf { it.isNotEmpty() }
                    snapLabel = "Eje Y"
                    snapKey = "y0"
                }
            }
        }
        for (i in extrema.indices) {
            val ex = extrema[i]
            if (ex.x !in xMin..xMax || ex.y !in yMin..yMax) continue
            val d = abs(toSx(ex.x) - curSx)
            if (d < bestDist) {
                bestDist = d
                snapX = ex.x
                snapY = ex.y
                snapYLabel = ex.label.takeIf { it.isNotEmpty() }
                snapLabel = if (ex.isMax) "Máx" else "Mín"
                snapKey = "e:$i"
            }
        }

        traceSolutionLabel = null
        if (snapX != null && snapY != null) {
            traceX = snapX
            traceY = snapY
            traceXLabel = null
            traceYLabel = snapYLabel
            traceSnapLabel = snapLabel
            if (allowHaptic && snapKey != lastSnapKey) {
                Theme.performHaptic(this, HapticFeedbackConstants.CLOCK_TICK)
            }
            lastSnapKey = snapKey
            return
        }

        traceSnapLabel = null
        lastSnapKey = null
        traceXLabel = null
        traceYLabel = null
        traceX = wx
        val previewY = interpolateY(curvePoints, wx)
        traceY = if (previewY != null && previewY.isFinite()) previewY else null

        if (queryEngine) {
            onRequestPoint?.invoke(wx) { pt ->
                val curTx = traceX ?: return@invoke
                if (traceSnapLabel != null || abs(curTx - wx) > xSpan * 1e-9) return@invoke
                if (pt.ok && pt.valid && pt.y.isFinite()) {
                    traceY = pt.y
                    traceXLabel = pt.xLabel.takeIf { it.isNotEmpty() }
                    traceYLabel = pt.yLabel.takeIf { it.isNotEmpty() }
                    invalidate()
                } else if (pt.ok && !pt.valid) {
                    traceY = null
                    traceXLabel = null
                    traceYLabel = null
                    invalidate()
                }
            }
        }
    }

    private fun clipSegmentY(
        x0: Double,
        y0: Double,
        x1: Double,
        y1: Double,
        loY: Double,
        hiY: Double
    ): DoubleArray? {
        if ((y0 < loY && y1 < loY) || (y0 > hiY && y1 > hiY)) return null
        var ax = x0
        var ay = y0
        var bx = x1
        var by = y1
        val dy = by - ay
        if (abs(dy) > 1e-300) {
            if (ay < loY) {
                val t = (loY - ay) / dy
                ax += (bx - ax) * t
                ay = loY
            } else if (ay > hiY) {
                val t = (hiY - ay) / dy
                ax += (bx - ax) * t
                ay = hiY
            }
            if (by < loY) {
                val t = (loY - ay) / (by - ay)
                bx = ax + (bx - ax) * t
                by = loY
            } else if (by > hiY) {
                val t = (hiY - ay) / (by - ay)
                bx = ax + (bx - ax) * t
                by = hiY
            }
        }
        if (!ax.isFinite() || !ay.isFinite() || !bx.isFinite() || !by.isFinite()) return null
        return doubleArrayOf(ax, ay, bx, by)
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

        val loClipY = yMin - ySpan * 0.1
        val hiClipY = yMax + ySpan * 0.1
        val dotR = paint.strokeWidth * 0.65f
        curvePath.reset()

        for (i in points.indices) {
            val pt = points[i]
            if (!pt.valid || !pt.x.isFinite() || !pt.y.isFinite()) continue

            val prev = if (i > 0) points[i - 1] else null
            val connectedPrev = !pt.breakBefore && prev != null && prev.valid && prev.x.isFinite() && prev.y.isFinite()
            val next = if (i + 1 < points.size) points[i + 1] else null
            val connectedNext = next != null && !next.breakBefore && next.valid && next.x.isFinite() && next.y.isFinite()

            if (connectedPrev) {
                val clipped = clipSegmentY(prev!!.x, prev.y, pt.x, pt.y, loClipY, hiClipY)
                if (clipped != null) {
                    curvePath.moveTo(toScreenX(clipped[0]), toScreenY(clipped[1]))
                    curvePath.lineTo(toScreenX(clipped[2]), toScreenY(clipped[3]))
                }
            } else if (!connectedNext && pt.y in loClipY..hiClipY && pt.x in xMin..xMax) {
                canvas.drawCircle(toScreenX(pt.x), toScreenY(pt.y), dotR, curveDotPaint)
            }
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
                    if (traceX != null) {
                        clearTrace()
                        invalidate()
                    } else {
                        updateTraceAtScreenX(downTouchX)
                    }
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

    private fun drawEllipsizedPill(
        canvas: Canvas,
        rawText: String,
        paint: TextPaint,
        centerX: Float,
        topY: Float,
        pillH: Float,
        hPad: Float,
        maxPillW: Float,
        minLeft: Float,
        maxRight: Float,
        bgPaint: Paint,
        strokePaint: Paint
    ) {
        val availTextW = max(dp(12f), maxPillW - hPad)
        val shown = TextUtils.ellipsize(rawText, paint, availTextW, TextUtils.TruncateAt.END).toString()
        val tw = paint.measureText(shown)
        val pillW = min(maxPillW, tw + hPad)
        val pillLeft = (centerX - pillW * 0.5f).coerceIn(minLeft, max(minLeft, maxRight - pillW))
        pillRect.set(pillLeft, topY, pillLeft + pillW, topY + pillH)
        canvas.drawRoundRect(pillRect, pillH * 0.5f, pillH * 0.5f, bgPaint)
        canvas.drawRoundRect(pillRect, pillH * 0.5f, pillH * 0.5f, strokePaint)
        paint.getFontMetrics(scratchFm)
        val textY = pillRect.centerY() - (scratchFm.ascent + scratchFm.descent) * 0.5f
        canvas.drawText(shown, pillRect.centerX(), textY, paint)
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

        val xSpan = (xMax - xMin).coerceAtLeast(1e-15)
        val ySpan = (yMax - yMin).coerceAtLeast(1e-15)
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

        // Numeric tick labels along axes (step-aware & clamped to stay visible at viewport edges)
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
                    canvas.drawText(formatTick(gx, xStep), sx, xLabelY, tickTextPaint)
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
                    canvas.drawText(formatTick(gy, yStep), yLabelX, sy + dp(3.5f), tickTextPaint)
                }
            }
            gy += yStep
            guard++
        }

        val tx = traceX
        val ty = traceY

        if (isEquationMode) {
            if (solutionLines.isNotEmpty()) {
                val dotR = dp(4.5f)
                val pillH = dp(20f)
                val baseTop = if (tx != null && tx.isFinite()) dp(34f) else dp(10f)
                rowRight[0] = -1e6f
                rowRight[1] = -1e6f

                for (sol in solutionLines) {
                    if (!sol.x.isFinite() || sol.x < xMin || sol.x > xMax) continue
                    val sx = toScreenX(sol.x)
                    canvas.drawLine(sx, 0f, sx, h, solutionLinePaint)
                    if (axisY in -dp(8f)..(h + dp(8f))) {
                        canvas.drawCircle(sx, axisY, dotR + dp(1.2f), rootRingPaint)
                        canvas.drawCircle(sx, axisY, dotR, rootFillPaint)
                    }

                    val tag = "x = ${sol.label.ifEmpty { formatTick(sol.x, xStep) }}"
                    val estW = min(w - dp(12f), solutionTagTextPaint.measureText(tag) + dp(12f))
                    val estLeft = (sx - estW * 0.5f).coerceIn(dp(6f), max(dp(6f), w - dp(6f) - estW))
                    val rowIdx = if (estLeft >= rowRight[0] + dp(4f)) 0 else if (estLeft >= rowRight[1] + dp(4f)) 1 else 0
                    rowRight[rowIdx] = estLeft + estW
                    val pillTop = baseTop + rowIdx * (pillH + dp(4f))
                    drawEllipsizedPill(
                        canvas, tag, solutionTagTextPaint, sx, pillTop, pillH, dp(12f),
                        w - dp(12f), dp(6f), w - dp(6f), solutionTagBgPaint, solutionTagStrokePaint
                    )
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
                        ?: Theme.formatGroupedNumberString(formatTraceNum(tx, xSpan))
                    "x = $xTxt · $traceSnapLabel"
                } else {
                    "x = ${Theme.formatGroupedNumberString(formatTraceNum(tx, xSpan))}"
                }
                drawEllipsizedPill(
                    canvas, label, tracePillTextPaint, w * 0.5f, dp(8f), dp(22f), dp(18f),
                    w - dp(16f), dp(8f), w - dp(8f), tracePillBgPaint, tracePillStrokePaint
                )
            }
        } else {
            drawCurve(canvas, curvePoints, curvePaint, w, h, xSpan, ySpan)

            if (extrema.isNotEmpty()) {
                val d = dp(3.8f)
                for (ex in extrema) {
                    if (ex.x !in xMin..xMax || ex.y !in yMin..yMax) continue
                    val sx = toScreenX(ex.x)
                    val sy = toScreenY(ex.y)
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

            yIntercept?.let { yi ->
                if (yi.x in xMin..xMax && yi.y in yMin..yMax) {
                    val sx = toScreenX(yi.x)
                    val sy = toScreenY(yi.y)
                    canvas.drawCircle(sx, sy, dp(4.7f), rootRingPaint)
                    canvas.drawCircle(sx, sy, dp(3.5f), yIntPaint)
                }
            }

            if (roots.isNotEmpty() && axisY in -dp(8f)..(h + dp(8f))) {
                val dotR = dp(4.3f)
                for (r in roots) {
                    if (!r.isFinite() || r < xMin || r > xMax) continue
                    val sx = toScreenX(r)
                    canvas.drawCircle(sx, axisY, dotR + dp(1.2f), rootRingPaint)
                    canvas.drawCircle(sx, axisY, dotR, rootFillPaint)
                }
            }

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
                val gxStr = traceXLabel ?: Theme.formatGroupedNumberString(formatTraceNum(tx, xSpan))
                val gyStr = traceYLabel ?: Theme.formatGroupedNumberString(formatTraceNum(ty, ySpan))
                val snapSuffix = traceSnapLabel?.let { " · $it" } ?: ""
                val label = "x = $gxStr · y = $gyStr$snapSuffix"
                drawEllipsizedPill(
                    canvas, label, tracePillTextPaint, w * 0.5f, dp(8f), dp(22f), dp(18f),
                    w - dp(16f), dp(8f), w - dp(8f), tracePillBgPaint, tracePillStrokePaint
                )
            }
        }

        canvas.restore()
        canvas.drawRoundRect(boundsRect, radius, radius, borderPaint)
    }

    private fun formatTraceNum(v: Double, span: Double): String {
        val safeSpan = if (span.isFinite() && span > 0.0) span else 1.0
        val clean = if (abs(v) < safeSpan * 1e-12) 0.0 else v
        val a = abs(clean)
        val raw = if (a == 0.0) {
            "0"
        } else if (a >= 1e5 || a < 1e-3 || safeSpan < 1e-3) {
            val digits = when {
                safeSpan < a * 1e-3 -> 5
                safeSpan < a * 1e-1 -> 4
                else -> 3
            }
            String.format(Locale.US, "%.${digits}e", clean)
        } else {
            val decimals = ceil(-log10(max(safeSpan / 500.0, 1e-9))).toInt().coerceIn(2, 6)
            String.format(Locale.US, "%.${decimals}f", clean).trimEnd('0').trimEnd('.')
        }
        return raw.replace(".", decimalSeparator)
    }

    private fun niceStep(rawStep: Double): Double {
        val safe = max(rawStep, 1e-15)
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

    private fun formatTick(v: Double, step: Double): String {
        val safeStep = if (step.isFinite() && step > 0.0) step else 1.0
        val clean = if (abs(v) < safeStep * 1e-6) 0.0 else v
        val a = abs(clean)
        val raw = if (a == 0.0) {
            "0"
        } else if (a >= 1e4 || a < 1e-2 || safeStep < 1e-2) {
            val digits = when {
                safeStep < a * 1e-3 -> 4
                safeStep < a * 1e-1 -> 3
                else -> 2
            }
            String.format(Locale.US, "%.${digits}e", clean)
        } else {
            val decimals = ceil(-log10(max(safeStep, 1e-9))).toInt().coerceIn(0, 6)
            val s = String.format(Locale.US, "%.${decimals}f", clean)
            if (s.contains('.')) s.trimEnd('0').trimEnd('.') else s
        }
        return raw.replace(".", decimalSeparator)
    }
}
