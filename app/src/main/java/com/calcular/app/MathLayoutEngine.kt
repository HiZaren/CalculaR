package com.calcular.app

import android.content.Context
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

data class CaretTarget(
    val slotId: Int,
    val offset: Int,
    val x: Float,
    val topY: Float,
    val bottomY: Float,
    val depth: Int
)

data class SlotRect(
    val slotId: Int,
    val rect: RectF,
    val depth: Int
)

data class MathLayoutResult(
    val rootBox: MathLayoutEngine.SlotBox,
    val width: Float,
    val height: Float,
    val baselineY: Float,
    val caretTargets: List<CaretTarget>,
    val slotRects: List<SlotRect>
) {
    fun findCaret(slotId: Int, offset: Int): CaretTarget? {
        var fallback: CaretTarget? = null
        for (t in caretTargets) {
            if (t.slotId == slotId) {
                if (t.offset == offset) return t
                if (fallback == null || abs(t.offset - offset) < abs(fallback.offset - offset)) {
                    fallback = t
                }
            }
        }
        return fallback ?: caretTargets.lastOrNull()
    }

    /**
     * Exact 2D hit-test across all laid-out slots and offsets.
     * Strict-matches nested sub-slots (`depth > 0`, deepest wins) without letting the root
     * slot (`depth == 0`) lock out nearby small sub-slots, then falls through to global
     * vertically-weighted closest CaretTarget so tapping near small exponents/fractions
     * reliably enters the sub-slot.
     */
    fun hitTest(x: Float, y: Float): CaretTarget? {
        if (caretTargets.isEmpty()) return null

        // 1. Check strict containment in nested SlotRects ONLY (depth > 0; deepest wins).
        var bestSlotId = -1
        var bestDepth = 0
        var bestRectArea = Float.MAX_VALUE
        for (sr in slotRects) {
            if (sr.depth <= 0) continue
            if (sr.rect.contains(x, y)) {
                val area = sr.rect.width() * sr.rect.height()
                if (sr.depth > bestDepth || (sr.depth == bestDepth && area < bestRectArea)) {
                    bestDepth = sr.depth
                    bestSlotId = sr.slotId
                    bestRectArea = area
                }
            }
        }

        // 2. If inside a nested slot, pick the closest CaretTarget inside that slot.
        if (bestSlotId >= 0) {
            var bestTarget: CaretTarget? = null
            var bestScore = Float.MAX_VALUE
            for (t in caretTargets) {
                if (t.slotId != bestSlotId) continue
                val score = caretScore(t, x, y)
                if (score < bestScore) {
                    bestScore = score
                    bestTarget = t
                }
            }
            if (bestTarget != null) return bestTarget
        }

        // 3. Otherwise find the globally closest CaretTarget across the entire tree,
        // weighting vertical distance 2.5x heavier than horizontal.
        var bestTarget: CaretTarget? = null
        var bestScore = Float.MAX_VALUE
        for (t in caretTargets) {
            val score = caretScore(t, x, y)
            if (score < bestScore) {
                bestScore = score
                bestTarget = t
            }
        }
        return bestTarget
    }

    private fun caretScore(t: CaretTarget, x: Float, y: Float): Float {
        val dx = x - t.x
        val dy = when {
            y < t.topY -> t.topY - y
            y > t.bottomY -> y - t.bottomY
            else -> 0f
        }
        val weightedDy = dy * 2.5f
        return dx * dx + weightedDy * weightedDy
    }
}

/**
 * Pure Android Canvas 2D mathematical layout & vector rendering engine.
 * Supports nested fractions, vector roots, powers, superscript x10^box,
 * log_base(arg), d/dx, vector definite integrals, vector Σ/Π big operators,
 * auto-scaling |...| absolute value bars, auto-scaling parentheses with ghost
 * closing hints and matching-pair highlight, and exact 2D caret hit-testing.
 */
class MathLayoutEngine(context: Context) {

    private val density = context.resources.displayMetrics.density
    private val minTextSizePx = Theme.sp(context, 10.5f)
    private val dashEffect = DashPathEffect(floatArrayOf(dp(3.5f), dp(2.5f)), 0f)

    private val textPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = AppFonts.monoMedium
        color = Theme.TEXT_PRIMARY
    }
    private val scratchFm = Paint.FontMetrics()
    private val scratchFm2 = Paint.FontMetrics()
    private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
        color = Theme.TEXT_PRIMARY
    }
    private val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
    }
    private val slotStrokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val scratchPath = Path()
    private val scratchRect = RectF()

    private fun dp(v: Float): Float = v * density

    fun refreshTheme() {
        textPaint.color = Theme.TEXT_PRIMARY
        strokePaint.color = Theme.TEXT_PRIMARY
    }

    sealed class MathBox {
        abstract val width: Float
        abstract val ascent: Float
        abstract val descent: Float
        val height: Float get() = ascent + descent
    }

    data class LineEntry(
        val nodeIndex: Int,
        var box: MathBox,
        var relX: Float = 0f,
        val isStandaloneLParen: Boolean = false,
        val isStandaloneRParen: Boolean = false,
        val isFuncOpener: Boolean = false
    )

    data class ParenPair(
        val openEntryIdx: Int,
        val closeEntryIdx: Int,
        val openNodeIndex: Int,
        val closeNodeIndex: Int
    )

    data class GhostParen(
        val scaled: Boolean,
        val topY: Float,
        val bottomY: Float,
        val width: Float,
        val textSize: Float
    )

    data class MeasuredLine(
        val entries: List<LineEntry>,
        val startOffset: Int,
        val endOffset: Int,
        val contentEndX: Float,
        val width: Float,
        val ascent: Float,
        val descent: Float,
        val parenPairs: List<ParenPair> = emptyList(),
        val ghostParens: List<GhostParen> = emptyList(),
        var relX: Float = 0f,
        var relBaselineY: Float = 0f
    )

    class SlotBox(
        val slot: SlotNode,
        val textSize: Float,
        val depth: Int,
        val lines: List<MeasuredLine>,
        val isEmptyPlaceholder: Boolean,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float
    ) : MathBox()

    private class TextBox(
        val text: String,
        val textSize: Float,
        val color: Int,
        val italic: Boolean,
        val bold: Boolean,
        val padLeft: Float,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float,
        val groupedBreaks: IntArray? = null,
        val groupGap: Float = 0f
    ) : MathBox()

    private class ScaledParenBox(
        val left: Boolean,
        val textSize: Float,
        val topY: Float,
        val bottomY: Float,
        val color: Int,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float
    ) : MathBox()

    private class FuncBox(
        val prefix: String,
        val sup: String,
        val suffix: String,
        val textSize: Float,
        val supSize: Float,
        val padL: Float,
        val prefixW: Float,
        val supW: Float,
        val supLift: Float,
        val suffixW: Float,
        val scaledParen: Boolean,
        val parenTopY: Float,
        val parenBottomY: Float,
        val color: Int,
        val supColor: Int,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float
    ) : MathBox() {
        fun withScaledParen(parenW: Float, topY: Float, bottomY: Float): FuncBox = FuncBox(
            prefix = prefix,
            sup = sup,
            suffix = suffix,
            textSize = textSize,
            supSize = supSize,
            padL = padL,
            prefixW = prefixW,
            supW = supW,
            supLift = supLift,
            suffixW = parenW,
            scaledParen = true,
            parenTopY = topY,
            parenBottomY = bottomY,
            color = color,
            supColor = supColor,
            width = prefixW + supW + parenW,
            ascent = max(ascent, -topY),
            descent = max(descent, bottomY)
        )
    }

    private class ConstBox(
        val text: String,
        val sub: String,
        val italic: Boolean,
        val textSize: Float,
        val subSize: Float,
        val textW: Float,
        val subDrop: Float,
        val color: Int,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float
    ) : MathBox()

    private class FracBox(
        val numBox: SlotBox,
        val denBox: SlotBox,
        val textSize: Float,
        val axisHeight: Float,
        val barThickness: Float,
        val outerPad: Float,
        val barWidth: Float,
        val numOffsetY: Float,
        val denOffsetY: Float,
        val color: Int,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float
    ) : MathBox()

    private class SqrtBox(
        val indexBox: SlotBox?,
        val bodyBox: SlotBox,
        val textSize: Float,
        val indexShiftX: Float,
        val indexOffsetY: Float,
        val hookWidth: Float,
        val topOffsetY: Float,
        val bottomOffsetY: Float,
        val rightPad: Float,
        val strokeWidth: Float,
        val color: Int,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float
    ) : MathBox()

    private class PowBox(
        val baseBox: SlotBox,
        val expBox: SlotBox,
        val expOffsetY: Float,
        val gap: Float,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float
    ) : MathBox()

    private class Pow10Box(
        val expBox: SlotBox,
        val textSize: Float,
        val padLeft: Float,
        val timesWidth: Float,
        val timesGap: Float,
        val tenWidth: Float,
        val expGap: Float,
        val expOffsetY: Float,
        val opColor: Int,
        val mainColor: Int,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float
    ) : MathBox()

    private class LogNBox(
        val baseBox: SlotBox,
        val argBox: SlotBox,
        val textSize: Float,
        val logWidth: Float,
        val baseOffsetY: Float,
        val parenW: Float,
        val argTopY: Float,
        val argBottomY: Float,
        val color: Int,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float
    ) : MathBox()

    private class DerivBox(
        val exprBox: SlotBox,
        val atBox: SlotBox,
        val textSize: Float,
        val dSize: Float,
        val dFracWidth: Float,
        val dBarOffsetY: Float,
        val dNumOffsetY: Float,
        val dDenOffsetY: Float,
        val dNumW: Float,
        val dDenW: Float,
        val dPrefixW: Float,
        val parenW: Float,
        val evalTopY: Float,
        val evalBottomY: Float,
        val xEqWidth: Float,
        val atSize: Float,
        val atOffsetY: Float,
        val mainColor: Int,
        val opColor: Int,
        val varColor: Int,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float
    ) : MathBox()

    private class IntegBox(
        val exprBox: SlotBox,
        val lowerBox: SlotBox,
        val upperBox: SlotBox,
        val textSize: Float,
        val symWidth: Float,
        val symAscent: Float,
        val symDescent: Float,
        val boundsGapX: Float,
        val boundsWidth: Float,
        val upperOffsetY: Float,
        val lowerOffsetY: Float,
        val exprGapX: Float,
        val dxGapX: Float,
        val dWidth: Float,
        val xWidth: Float,
        val mainColor: Int,
        val opColor: Int,
        val varColor: Int,
        val dColor: Int,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float
    ) : MathBox()

    private class BigOpBox(
        val isProduct: Boolean,
        val exprBox: SlotBox,
        val lowerBox: SlotBox,
        val upperBox: SlotBox,
        val textSize: Float,
        val boundSize: Float,
        val symWidth: Float,
        val symTopOffsetY: Float,
        val symBottomOffsetY: Float,
        val opColWidth: Float,
        val xWidth: Float,
        val xEqWidth: Float,
        val xEqGap: Float,
        val lowerTotalWidth: Float,
        val upperOffsetY: Float,
        val lowerOffsetY: Float,
        val exprGapX: Float,
        val opColor: Int,
        val varColor: Int,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float
    ) : MathBox()

    private class AbsBox(
        val bodyBox: SlotBox,
        val textSize: Float,
        val padOuter: Float,
        val barStrokeW: Float,
        val padInner: Float,
        val barSlotW: Float,
        val barTopOffsetY: Float,
        val barBottomOffsetY: Float,
        val color: Int,
        override val width: Float,
        override val ascent: Float,
        override val descent: Float
    ) : MathBox()

    fun layout(
        slot: SlotNode,
        baseTextSizePx: Float,
        defaultColor: Int = Theme.TEXT_PRIMARY,
        rightAlign: Boolean = false,
        recordTargets: Boolean = true,
        mutedPalette: Boolean = false
    ): MathLayoutResult {
        val rootBox = measureSlot(
            slot = slot,
            textSize = baseTextSizePx,
            depth = 0,
            defaultColor = defaultColor,
            rightAlign = rightAlign,
            mutedPalette = mutedPalette,
            includeGhostRoom = recordTargets
        )
        val targets = if (recordTargets) ArrayList<CaretTarget>(32) else emptyList()
        val rects = if (recordTargets) ArrayList<SlotRect>(8) else emptyList()
        val baselineY = rootBox.ascent

        if (recordTargets) {
            collectTargets(
                box = rootBox,
                originX = 0f,
                baselineY = baselineY,
                targets = targets as ArrayList<CaretTarget>,
                rects = rects as ArrayList<SlotRect>
            )
        }

        return MathLayoutResult(
            rootBox = rootBox,
            width = rootBox.width,
            height = rootBox.height,
            baselineY = baselineY,
            caretTargets = targets,
            slotRects = rects
        )
    }

    fun draw(
        canvas: Canvas,
        result: MathLayoutResult,
        originX: Float,
        originY: Float,
        activeSlotId: Int = -1,
        cursorSlotId: Int = -1,
        cursorOffset: Int = -1
    ) {
        drawSlot(
            canvas = canvas,
            box = result.rootBox,
            originX = originX,
            baselineY = originY + result.baselineY,
            activeSlotId = activeSlotId,
            cursorSlotId = cursorSlotId,
            cursorOffset = cursorOffset
        )
    }

    private fun configureFont(size: Float, italic: Boolean = false, bold: Boolean = false) {
        textPaint.textSize = size
        textPaint.typeface = when {
            italic -> AppFonts.monoItalic
            bold -> AppFonts.monoBold
            else -> AppFonts.monoMedium
        }
    }

    private fun lineMetrics(size: Float): Pair<Float, Float> {
        configureFont(size)
        textPaint.getFontMetrics(scratchFm)
        return Pair(-scratchFm.ascent, scratchFm.descent)
    }

    private fun measureSlot(
        slot: SlotNode,
        textSize: Float,
        depth: Int,
        defaultColor: Int,
        rightAlign: Boolean,
        mutedPalette: Boolean,
        includeGhostRoom: Boolean
    ): SlotBox {
        val (baseAscent, baseDescent) = lineMetrics(textSize)
        if (slot.nodes.isEmpty() || depth > 48) {
            return if (depth > 0) {
                val boxW = max(dp(11f), textSize * 0.62f)
                val boxAsc = textSize * 0.72f
                val boxDesc = textSize * 0.16f
                val line = MeasuredLine(emptyList(), 0, 0, boxW, boxW, boxAsc, boxDesc)
                SlotBox(slot, textSize, depth, listOf(line), true, boxW, boxAsc, boxDesc)
            } else {
                val line = MeasuredLine(emptyList(), 0, 0, 0f, 0f, baseAscent, baseDescent)
                SlotBox(slot, textSize, depth, listOf(line), false, 0f, baseAscent, baseDescent)
            }
        }

        val lines = ArrayList<MeasuredLine>(1)
        var currentEntries = ArrayList<LineEntry>()
        var lineStartOffset = 0

        fun finishLine(endOffset: Int) {
            // Pair matching parentheses on this line and auto-scale tall enclosed expressions
            val openStack = ArrayDeque<Int>()
            val parenPairs = ArrayList<ParenPair>()
            val ghostParens = ArrayList<GhostParen>()
            val scaleThreshold = textSize * 0.16f

            fun upgradeOpener(openIdx: Int, topY: Float, bottomY: Float, parenW: Float) {
                val entry = currentEntries[openIdx]
                val existing = entry.box
                if (entry.isFuncOpener && existing is FuncBox) {
                    entry.box = existing.withScaledParen(parenW, topY, bottomY)
                } else if (entry.isStandaloneLParen) {
                    entry.box = ScaledParenBox(
                        left = true,
                        textSize = textSize,
                        topY = topY,
                        bottomY = bottomY,
                        color = defaultColor,
                        width = parenW,
                        ascent = -topY,
                        descent = bottomY
                    )
                }
            }

            for (idx in currentEntries.indices) {
                val entry = currentEntries[idx]
                if (entry.isStandaloneLParen || entry.isFuncOpener) {
                    openStack.addLast(idx)
                } else if (entry.isStandaloneRParen && openStack.isNotEmpty()) {
                    val openIdx = openStack.removeLast()
                    var encAsc = baseAscent
                    var encDesc = baseDescent
                    for (k in (openIdx + 1) until idx) {
                        val b = currentEntries[k].box
                        if (b.ascent > encAsc) encAsc = b.ascent
                        if (b.descent > encDesc) encDesc = b.descent
                    }
                    if (encAsc > baseAscent + scaleThreshold || encDesc > baseDescent + scaleThreshold) {
                        val padY = textSize * 0.04f
                        val topY = -(encAsc + padY)
                        val bottomY = encDesc + padY
                        val parenW = max(textSize * 0.34f, min(textSize * 0.50f, (bottomY - topY) * 0.16f))
                        upgradeOpener(openIdx, topY, bottomY, parenW)
                        entry.box = ScaledParenBox(
                            left = false,
                            textSize = textSize,
                            topY = topY,
                            bottomY = bottomY,
                            color = defaultColor,
                            width = parenW,
                            ascent = -topY,
                            descent = bottomY
                        )
                    }
                    parenPairs.add(
                        ParenPair(
                            openEntryIdx = openIdx,
                            closeEntryIdx = idx,
                            openNodeIndex = currentEntries[openIdx].nodeIndex,
                            closeNodeIndex = entry.nodeIndex
                        )
                    )
                }
            }

            // Unclosed openers: scale opener if tall and record subtle ghost closing parens
            if (openStack.isNotEmpty()) {
                configureFont(textSize)
                val plainRpW = textPaint.measureText(")")
                while (openStack.isNotEmpty()) {
                    val openIdx = openStack.removeLast()
                    var encAsc = baseAscent
                    var encDesc = baseDescent
                    for (k in (openIdx + 1) until currentEntries.size) {
                        val b = currentEntries[k].box
                        if (b.ascent > encAsc) encAsc = b.ascent
                        if (b.descent > encDesc) encDesc = b.descent
                    }
                    val needsScale = encAsc > baseAscent + scaleThreshold || encDesc > baseDescent + scaleThreshold
                    if (needsScale) {
                        val padY = textSize * 0.04f
                        val topY = -(encAsc + padY)
                        val bottomY = encDesc + padY
                        val parenW = max(textSize * 0.34f, min(textSize * 0.50f, (bottomY - topY) * 0.16f))
                        upgradeOpener(openIdx, topY, bottomY, parenW)
                        if (ghostParens.size < 3) {
                            ghostParens.add(GhostParen(true, topY, bottomY, parenW, textSize))
                        }
                    } else if (ghostParens.size < 3) {
                        ghostParens.add(GhostParen(false, -baseAscent, baseDescent, plainRpW, textSize))
                    }
                }
            }

            val extraLeftGap = if (Theme.thousandsGroupingEnabled && currentEntries.size >= 4) {
                val gaps = FloatArray(currentEntries.size)
                val gapPx = textSize * 0.18f
                fun isSingleDigit(idx: Int): Boolean {
                    val b = currentEntries[idx].box
                    return b is TextBox && !b.italic && !b.bold && b.text.length == 1 && b.text[0] in '0'..'9'
                }
                fun isDecimalSep(idx: Int): Boolean {
                    val b = currentEntries[idx].box
                    return b is TextBox && (b.text == "." || b.text == ",")
                }
                var i = 0
                while (i < currentEntries.size) {
                    if (isSingleDigit(i)) {
                        val skip = i > 0 && isDecimalSep(i - 1)
                        var j = i
                        while (j < currentEntries.size && isSingleDigit(j)) j++
                        val len = j - i
                        if (!skip && len >= 4) {
                            for (k in 1 until len) {
                                if ((len - k) % 3 == 0) {
                                    gaps[i + k] = gapPx
                                }
                            }
                        }
                        i = j
                    } else {
                        i++
                    }
                }
                gaps
            } else {
                null
            }

            var x = 0f
            var asc = baseAscent
            var desc = baseDescent
            for (idx in currentEntries.indices) {
                val entry = currentEntries[idx]
                if (extraLeftGap != null) x += extraLeftGap[idx]
                entry.relX = x
                x += entry.box.width
                if (entry.box.ascent > asc) asc = entry.box.ascent
                if (entry.box.descent > desc) desc = entry.box.descent
            }
            val contentEndX = x
            var totalW = contentEndX
            if (includeGhostRoom && ghostParens.isNotEmpty()) {
                for (g in ghostParens) {
                    totalW += g.width
                    if (-g.topY > asc) asc = -g.topY
                    if (g.bottomY > desc) desc = g.bottomY
                }
            }

            lines.add(
                MeasuredLine(
                    entries = currentEntries,
                    startOffset = lineStartOffset,
                    endOffset = endOffset,
                    contentEndX = contentEndX,
                    width = totalW,
                    ascent = asc,
                    descent = desc,
                    parenPairs = parenPairs,
                    ghostParens = ghostParens
                )
            )
            currentEntries = ArrayList()
        }

        for (i in slot.nodes.indices) {
            val node = slot.nodes[i]
            if (node is MathNode.Newline) {
                finishLine(i)
                lineStartOffset = i + 1
            } else {
                val measured = measureNode(node, textSize, depth, defaultColor, mutedPalette, includeGhostRoom)
                val isLParen = (node is MathNode.Text && node.text == "(") ||
                    (node is MathNode.Op && node.text == "(")
                val isRParen = (node is MathNode.Text && node.text == ")") ||
                    (node is MathNode.Op && node.text == ")")
                val isFunc = node is MathNode.Func
                currentEntries.add(
                    LineEntry(
                        nodeIndex = i,
                        box = measured,
                        isStandaloneLParen = isLParen,
                        isStandaloneRParen = isRParen,
                        isFuncOpener = isFunc
                    )
                )
            }
        }
        finishLine(slot.nodes.size)

        if (lines.size == 1) {
            val line = lines[0]
            line.relX = 0f
            line.relBaselineY = 0f
            return SlotBox(slot, textSize, depth, lines, false, line.width, line.ascent, line.descent)
        }

        val maxW = lines.maxOf { it.width }
        val lineGap = textSize * 0.24f
        var curTop = 0f
        for (idx in lines.indices) {
            val line = lines[idx]
            line.relX = if (rightAlign) maxW - line.width else 0f
            val baseFromTop = curTop + line.ascent
            line.relBaselineY = baseFromTop - lines[0].ascent
            curTop += line.ascent + line.descent + if (idx < lines.lastIndex) lineGap else 0f
        }
        val firstAscent = lines[0].ascent
        val totalDescent = curTop - firstAscent
        return SlotBox(slot, textSize, depth, lines, false, maxW, firstAscent, totalDescent)
    }

    private fun measureNode(
        node: MathNode,
        textSize: Float,
        depth: Int,
        defaultColor: Int,
        mutedPalette: Boolean,
        includeGhostRoom: Boolean
    ): MathBox {
        return when (node) {
            is MathNode.Text -> measureText(node.text, textSize, defaultColor, node.italic, false, 0f, 0f)
            is MathNode.Op -> measureOp(node.text, textSize, defaultColor, mutedPalette)
            MathNode.Eq -> measureEq(textSize, defaultColor, mutedPalette)
            is MathNode.Func -> measureFunc(node, textSize, defaultColor, mutedPalette)
            is MathNode.Const -> measureConst(node, textSize, defaultColor, mutedPalette)
            is MathNode.Var -> measureVar(node, textSize, defaultColor, mutedPalette)
            is MathNode.Frac -> measureFrac(node, textSize, depth, defaultColor, mutedPalette, includeGhostRoom)
            is MathNode.Sqrt -> measureSqrt(null, node.body, textSize, depth, defaultColor, mutedPalette, includeGhostRoom)
            is MathNode.NthRoot -> measureSqrt(node.index, node.body, textSize, depth, defaultColor, mutedPalette, includeGhostRoom)
            is MathNode.Pow -> measurePow(node, textSize, depth, defaultColor, mutedPalette, includeGhostRoom)
            is MathNode.Pow10 -> measurePow10(node, textSize, depth, defaultColor, mutedPalette, includeGhostRoom)
            is MathNode.LogN -> measureLogN(node, textSize, depth, defaultColor, mutedPalette, includeGhostRoom)
            is MathNode.Deriv -> measureDeriv(node, textSize, depth, defaultColor, mutedPalette, includeGhostRoom)
            is MathNode.Integ -> measureInteg(node, textSize, depth, defaultColor, mutedPalette, includeGhostRoom)
            is MathNode.Sum -> measureBigOp(false, node.expr, node.lower, node.upper, textSize, depth, defaultColor, mutedPalette, includeGhostRoom)
            is MathNode.Prod -> measureBigOp(true, node.expr, node.lower, node.upper, textSize, depth, defaultColor, mutedPalette, includeGhostRoom)
            is MathNode.Abs -> measureAbs(node, textSize, depth, defaultColor, mutedPalette, includeGhostRoom)
            MathNode.Newline -> measureText("", textSize, defaultColor, false, false, 0f, 0f)
        }
    }

    private fun computeNumericGroupBreaks(text: String): IntArray? {
        if (text.length < 4) return null
        val n = text.length
        val out = ArrayList<Int>(4)
        var i = 0
        while (i < n) {
            val ch = text[i]
            if (ch in '0'..'9') {
                val prev = if (i > 0) text[i - 1] else '\u0000'
                val skip = prev == '.' || prev == ',' || prev == '^' || prev == '_' ||
                    prev in 'a'..'z' || prev in 'A'..'Z'
                var j = i
                while (j < n && text[j] in '0'..'9') j++
                val len = j - i
                if (!skip && len >= 4) {
                    for (k in 1 until len) {
                        if ((len - k) % 3 == 0) {
                            out.add(i + k)
                        }
                    }
                }
                i = j
            } else {
                i++
            }
        }
        return if (out.isEmpty()) null else out.toIntArray()
    }

    private fun measureText(
        text: String,
        textSize: Float,
        color: Int,
        italic: Boolean,
        bold: Boolean,
        padLeft: Float,
        padRight: Float
    ): TextBox {
        configureFont(textSize, italic = italic, bold = bold)
        textPaint.getFontMetrics(scratchFm)
        val fm = scratchFm
        val breaks = if (Theme.thousandsGroupingEnabled && !italic && !bold) {
            computeNumericGroupBreaks(text)
        } else {
            null
        }
        val groupGap = if (breaks != null) textSize * 0.18f else 0f
        val tw = if (breaks == null) {
            textPaint.measureText(text)
        } else {
            var acc = 0f
            var start = 0
            for (b in breaks) {
                acc += textPaint.measureText(text, start, b) + groupGap
                start = b
            }
            acc + textPaint.measureText(text, start, text.length)
        }
        return TextBox(
            text = text,
            textSize = textSize,
            color = color,
            italic = italic,
            bold = bold,
            padLeft = padLeft,
            width = padLeft + tw + padRight,
            ascent = -fm.ascent,
            descent = fm.descent,
            groupedBreaks = breaks,
            groupGap = groupGap
        )
    }

    private fun measureOp(text: String, textSize: Float, defaultColor: Int, mutedPalette: Boolean): TextBox {
        val isWordOp = text == "mod" || text == "nCr" || text == "nPr"
        val isBinarySpaced = text == "+" || text == "−" || text == "-" || text == "×" ||
            text == "÷" || text == "=" || text == "·" || text == "∠" ||
            isWordOp || text.startsWith("→") || text == "M+" || text == "M−"
        val pad = when {
            isWordOp -> textSize * 0.17f
            text == "∠" -> textSize * 0.10f
            isBinarySpaced -> textSize * 0.14f
            else -> textSize * 0.02f
        }
        val color = when {
            mutedPalette -> defaultColor
            text == "(" || text == ")" || text == "," || text == "." -> defaultColor
            else -> Theme.MATH_OP
        }
        val effectiveSize = if (isWordOp) max(minTextSizePx, textSize * 0.88f) else textSize
        return measureText(text, effectiveSize, color, italic = false, bold = false, padLeft = pad, padRight = pad)
    }

    private fun measureEq(textSize: Float, defaultColor: Int, mutedPalette: Boolean): TextBox {
        val pad = textSize * 0.28f
        val color = if (mutedPalette) defaultColor else Theme.MATH_EQ
        return measureText("=", textSize, color, italic = false, bold = true, padLeft = pad, padRight = pad)
    }

    private fun measureFunc(node: MathNode.Func, textSize: Float, defaultColor: Int, mutedPalette: Boolean): FuncBox {
        val prefix = node.text.removeSuffix("(")
        val suffix = "("
        val padL = textSize * 0.03f
        configureFont(textSize)
        textPaint.getFontMetrics(scratchFm)
        val fm = scratchFm
        val prefixTextW = textPaint.measureText(prefix)
        val suffixW = textPaint.measureText(suffix)

        if (node.sup.isEmpty()) {
            return FuncBox(
                prefix = prefix,
                sup = "",
                suffix = suffix,
                textSize = textSize,
                supSize = textSize,
                padL = padL,
                prefixW = padL + prefixTextW,
                supW = 0f,
                supLift = 0f,
                suffixW = suffixW,
                scaledParen = false,
                parenTopY = fm.ascent,
                parenBottomY = fm.descent,
                color = defaultColor,
                supColor = defaultColor,
                width = padL + prefixTextW + suffixW,
                ascent = -fm.ascent,
                descent = fm.descent
            )
        }

        val supSize = max(minTextSizePx, textSize * 0.60f)
        configureFont(supSize)
        textPaint.getFontMetrics(scratchFm2)
        val supFm = scratchFm2
        val supW = textPaint.measureText(node.sup)
        val supLift = textSize * 0.42f

        val ascent = max(-fm.ascent, supLift - supFm.ascent)
        val descent = fm.descent
        return FuncBox(
            prefix = prefix,
            sup = node.sup,
            suffix = suffix,
            textSize = textSize,
            supSize = supSize,
            padL = padL,
            prefixW = padL + prefixTextW,
            supW = supW,
            supLift = supLift,
            suffixW = suffixW,
            scaledParen = false,
            parenTopY = fm.ascent,
            parenBottomY = fm.descent,
            color = defaultColor,
            supColor = if (mutedPalette) defaultColor else Theme.MATH_OP,
            width = padL + prefixTextW + supW + suffixW,
            ascent = ascent,
            descent = descent
        )
    }

    private fun measureConst(node: MathNode.Const, textSize: Float, defaultColor: Int, mutedPalette: Boolean): MathBox {
        val color = if (mutedPalette) defaultColor else Theme.MATH_CONST
        if (node.sub.isEmpty()) {
            return measureText(node.text, textSize, color, italic = node.italic, bold = false, padLeft = textSize * 0.02f, padRight = textSize * 0.03f)
        }
        configureFont(textSize, italic = node.italic)
        textPaint.getFontMetrics(scratchFm)
        val fm = scratchFm
        val mainW = textPaint.measureText(node.text)

        val subSize = max(minTextSizePx * 0.9f, textSize * 0.62f)
        configureFont(subSize)
        textPaint.getFontMetrics(scratchFm2)
        val subFm = scratchFm2
        val subW = textPaint.measureText(node.sub)
        val subDrop = textSize * 0.22f
        val padR = textSize * 0.04f

        return ConstBox(
            text = node.text,
            sub = node.sub,
            italic = node.italic,
            textSize = textSize,
            subSize = subSize,
            textW = mainW,
            subDrop = subDrop,
            color = color,
            width = mainW + subW + padR,
            ascent = -fm.ascent,
            descent = max(fm.descent, subDrop + subFm.descent)
        )
    }

    private fun measureVar(node: MathNode.Var, textSize: Float, defaultColor: Int, mutedPalette: Boolean): MathBox {
        val isImag = node.text == "i"
        val isSingleLetter = node.text.length == 1 && node.text[0].isLetter()
        val color = when {
            mutedPalette -> defaultColor
            isImag -> Theme.CMPLX_CYAN
            else -> Theme.MATH_VAR
        }
        val padL = if (node.text == "Ans") textSize * 0.04f else textSize * 0.02f
        val padR = textSize * 0.04f
        return measureText(
            text = node.text,
            textSize = textSize,
            color = color,
            italic = isSingleLetter,
            bold = false,
            padLeft = padL,
            padRight = padR
        )
    }

    private fun measureFrac(
        node: MathNode.Frac,
        textSize: Float,
        depth: Int,
        defaultColor: Int,
        mutedPalette: Boolean,
        includeGhostRoom: Boolean
    ): FracBox {
        val scale = if (depth == 0) 0.80f else 0.84f
        val childSize = max(minTextSizePx, textSize * scale)
        val numBox = measureSlot(node.num, childSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)
        val denBox = measureSlot(node.den, childSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)

        val axisHeight = textSize * 0.30f
        val barThickness = max(dp(1.3f), textSize * 0.062f)
        val gapAbove = textSize * 0.14f
        val gapBelow = textSize * 0.15f
        val barPadX = textSize * 0.18f
        val outerPad = textSize * 0.12f

        val barWidth = max(numBox.width, denBox.width) + barPadX * 2f
        val totalWidth = barWidth + outerPad * 2f

        val numOffsetY = -(axisHeight + barThickness * 0.5f + gapAbove + numBox.descent)
        val denOffsetY = -axisHeight + barThickness * 0.5f + gapBelow + denBox.ascent

        val (baseAsc, baseDesc) = lineMetrics(textSize)
        val ascent = max(baseAsc, -numOffsetY + numBox.ascent + textSize * 0.04f)
        val descent = max(baseDesc, denOffsetY + denBox.descent + textSize * 0.04f)

        return FracBox(
            numBox = numBox,
            denBox = denBox,
            textSize = textSize,
            axisHeight = axisHeight,
            barThickness = barThickness,
            outerPad = outerPad,
            barWidth = barWidth,
            numOffsetY = numOffsetY,
            denOffsetY = denOffsetY,
            color = defaultColor,
            width = totalWidth,
            ascent = ascent,
            descent = descent
        )
    }

    private fun measureSqrt(
        indexSlot: SlotNode?,
        bodySlot: SlotNode,
        textSize: Float,
        depth: Int,
        defaultColor: Int,
        mutedPalette: Boolean,
        includeGhostRoom: Boolean
    ): SqrtBox {
        val bodyScale = if (depth >= 2) 0.92f else 1.0f
        val bodySize = max(minTextSizePx, textSize * bodyScale)
        val bodyBox = measureSlot(bodySlot, bodySize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)

        val strokeW = max(dp(1.4f), textSize * 0.064f)
        val topPad = textSize * 0.17f
        val rightPad = textSize * 0.14f
        val hookW = max(textSize * 0.52f, min(textSize * 0.80f, bodyBox.height * 0.26f))

        val topOffsetY = -(bodyBox.ascent + topPad)
        val bottomOffsetY = bodyBox.descent + textSize * 0.02f
        val midOffsetY = topOffsetY + (bottomOffsetY - topOffsetY) * 0.58f

        var indexBox: SlotBox? = null
        var indexShiftX = 0f
        var indexOffsetY = 0f
        var ascent = max(bodyBox.ascent + topPad + strokeW, lineMetrics(textSize).first)

        if (indexSlot != null) {
            val idxSize = max(minTextSizePx * 0.9f, textSize * 0.56f)
            val idx = measureSlot(indexSlot, idxSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)
            indexBox = idx
            indexShiftX = max(textSize * 0.06f, idx.width - hookW * 0.44f)
            // Seat the index cleanly in the radical hook pocket above midOffsetY regardless of radicand height
            val pocketGap = max(dp(2.0f), textSize * 0.08f)
            indexOffsetY = midOffsetY - pocketGap - idx.descent
            ascent = max(ascent, -indexOffsetY + idx.ascent + strokeW * 0.5f)
        }

        val totalWidth = indexShiftX + hookW + bodyBox.width + rightPad
        val descent = max(bottomOffsetY + strokeW * 0.5f, lineMetrics(textSize).second)

        return SqrtBox(
            indexBox = indexBox,
            bodyBox = bodyBox,
            textSize = textSize,
            indexShiftX = indexShiftX,
            indexOffsetY = indexOffsetY,
            hookWidth = hookW,
            topOffsetY = topOffsetY,
            bottomOffsetY = bottomOffsetY,
            rightPad = rightPad,
            strokeWidth = strokeW,
            color = defaultColor,
            width = totalWidth,
            ascent = ascent,
            descent = descent
        )
    }

    private fun measurePow(
        node: MathNode.Pow,
        textSize: Float,
        depth: Int,
        defaultColor: Int,
        mutedPalette: Boolean,
        includeGhostRoom: Boolean
    ): PowBox {
        val baseBox = measureSlot(node.base, textSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)
        val expSize = max(minTextSizePx, textSize * 0.68f)
        val expBox = measureSlot(node.exp, expSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)

        val axisHeight = textSize * 0.30f
        val idealLift = max(
            textSize * 0.42f,
            baseBox.ascent - expBox.ascent * 0.34f + expBox.descent * 0.40f
        )
        val safeLift = max(idealLift, axisHeight + textSize * 0.06f + expBox.descent)
        val gap = textSize * 0.04f

        val ascent = max(baseBox.ascent, safeLift + expBox.ascent)
        val descent = max(baseBox.descent, expBox.descent - safeLift)

        return PowBox(
            baseBox = baseBox,
            expBox = expBox,
            expOffsetY = -safeLift,
            gap = gap,
            width = baseBox.width + gap + expBox.width + textSize * 0.04f,
            ascent = ascent,
            descent = descent
        )
    }

    private fun measurePow10(
        node: MathNode.Pow10,
        textSize: Float,
        depth: Int,
        defaultColor: Int,
        mutedPalette: Boolean,
        includeGhostRoom: Boolean
    ): Pow10Box {
        val padLeft = textSize * 0.08f
        val timesGap = textSize * 0.05f
        val expGap = textSize * 0.05f

        configureFont(textSize)
        textPaint.getFontMetrics(scratchFm)
        val baseAsc = -scratchFm.ascent
        val baseDesc = scratchFm.descent
        val timesW = textPaint.measureText("×")
        val tenW = textPaint.measureText("10")

        val expSize = max(minTextSizePx, textSize * 0.68f)
        val expBox = measureSlot(node.exp, expSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)

        val axisHeight = textSize * 0.30f
        val idealLift = max(
            textSize * 0.46f,
            baseAsc - expBox.ascent * 0.28f + expBox.descent * 0.45f
        )
        val safeLift = max(idealLift, axisHeight + textSize * 0.08f + expBox.descent)

        val ascent = max(baseAsc, safeLift + expBox.ascent)
        val descent = max(baseDesc, expBox.descent - safeLift)
        val totalW = padLeft + timesW + timesGap + tenW + expGap + expBox.width + textSize * 0.05f

        return Pow10Box(
            expBox = expBox,
            textSize = textSize,
            padLeft = padLeft,
            timesWidth = timesW,
            timesGap = timesGap,
            tenWidth = tenW,
            expGap = expGap,
            expOffsetY = -safeLift,
            opColor = if (mutedPalette) defaultColor else Theme.MATH_OP,
            mainColor = defaultColor,
            width = totalW,
            ascent = ascent,
            descent = descent
        )
    }

    private fun measureLogN(
        node: MathNode.LogN,
        textSize: Float,
        depth: Int,
        defaultColor: Int,
        mutedPalette: Boolean,
        includeGhostRoom: Boolean
    ): LogNBox {
        configureFont(textSize)
        textPaint.getFontMetrics(scratchFm)
        val baseAsc = -scratchFm.ascent
        val baseDesc = scratchFm.descent
        val logW = textPaint.measureText("log")

        val subSize = max(minTextSizePx * 0.95f, textSize * 0.62f)
        val baseBox = measureSlot(node.base, subSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)
        val argBox = measureSlot(node.arg, textSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)

        val baseOffsetY = max(textSize * 0.28f, baseBox.ascent - textSize * 0.12f)
        val parenW = max(textSize * 0.30f, min(textSize * 0.44f, argBox.height * 0.16f))
        val argTopY = -max(baseAsc, argBox.ascent)
        val argBottomY = max(baseDesc, argBox.descent)

        val totalW = textSize * 0.04f + logW + baseBox.width + textSize * 0.04f + parenW + argBox.width + parenW + textSize * 0.04f
        val ascent = max(baseAsc, -argTopY)
        val descent = max(argBottomY, baseOffsetY + baseBox.descent)

        return LogNBox(
            baseBox = baseBox,
            argBox = argBox,
            textSize = textSize,
            logWidth = logW,
            baseOffsetY = baseOffsetY,
            parenW = parenW,
            argTopY = argTopY,
            argBottomY = argBottomY,
            color = defaultColor,
            width = totalW,
            ascent = ascent,
            descent = descent
        )
    }

    private fun measureDeriv(
        node: MathNode.Deriv,
        textSize: Float,
        depth: Int,
        defaultColor: Int,
        mutedPalette: Boolean,
        includeGhostRoom: Boolean
    ): DerivBox {
        val dSize = max(minTextSizePx, textSize * 0.70f)
        configureFont(dSize)
        textPaint.getFontMetrics(scratchFm)
        val dAsc = -scratchFm.ascent
        val dDesc = scratchFm.descent
        val dNumW = textPaint.measureText("d")
        val dPrefixW = textPaint.measureText("d")
        configureFont(dSize, italic = true)
        val xW = textPaint.measureText("x")
        val dDenW = dPrefixW + xW

        val axisHeight = textSize * 0.30f
        val dBarOffsetY = -axisHeight
        val barGap = textSize * 0.10f
        val dNumOffsetY = dBarOffsetY - barGap - dDesc
        val dDenOffsetY = dBarOffsetY + barGap + dAsc
        val dFracW = max(dNumW, dDenW) + textSize * 0.22f

        val exprBox = measureSlot(node.expr, textSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)
        val (baseAsc, baseDesc) = lineMetrics(textSize)
        val parenW = max(textSize * 0.30f, min(textSize * 0.44f, exprBox.height * 0.16f))
        val evalTopY = -max(max(baseAsc, exprBox.ascent), -dNumOffsetY + dAsc)
        val evalBottomY = max(max(baseDesc, exprBox.descent), dDenOffsetY + dDesc)

        val atSize = max(minTextSizePx * 0.95f, textSize * 0.64f)
        val atBox = measureSlot(node.at, atSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)
        configureFont(atSize, italic = true)
        val eqXW = textPaint.measureText("x")
        configureFont(atSize)
        val eqSignW = textPaint.measureText("=")
        val xEqWidth = eqXW + eqSignW
        val atOffsetY = evalBottomY - atBox.descent * 0.35f

        val totalW = dFracW + textSize * 0.08f + parenW + exprBox.width + parenW +
            textSize * 0.14f + xEqWidth + atBox.width + textSize * 0.08f
        val ascent = max(-evalTopY, -dNumOffsetY + dAsc)
        val descent = max(evalBottomY, atOffsetY + atBox.descent)

        return DerivBox(
            exprBox = exprBox,
            atBox = atBox,
            textSize = textSize,
            dSize = dSize,
            dFracWidth = dFracW,
            dBarOffsetY = dBarOffsetY,
            dNumOffsetY = dNumOffsetY,
            dDenOffsetY = dDenOffsetY,
            dNumW = dNumW,
            dDenW = dDenW,
            dPrefixW = dPrefixW,
            parenW = parenW,
            evalTopY = evalTopY,
            evalBottomY = evalBottomY,
            xEqWidth = xEqWidth,
            atSize = atSize,
            atOffsetY = atOffsetY,
            mainColor = defaultColor,
            opColor = if (mutedPalette) defaultColor else Theme.MATH_OP,
            varColor = if (mutedPalette) defaultColor else Theme.MATH_VAR,
            width = totalW,
            ascent = ascent,
            descent = descent
        )
    }

    private fun measureInteg(
        node: MathNode.Integ,
        textSize: Float,
        depth: Int,
        defaultColor: Int,
        mutedPalette: Boolean,
        includeGhostRoom: Boolean
    ): IntegBox {
        val exprBox = measureSlot(node.expr, textSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)
        val boundSize = max(minTextSizePx * 0.9f, textSize * 0.56f)
        val upperBox = measureSlot(node.upper, boundSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)
        val lowerBox = measureSlot(node.lower, boundSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)

        var symAscent = max(exprBox.ascent + textSize * 0.28f, textSize * 1.15f)
        var symDescent = max(exprBox.descent + textSize * 0.24f, textSize * 0.56f)

        // Prevent tall fraction bounds from ever colliding vertically around the math axis
        val axisOffsetY = -textSize * 0.30f
        val halfGap = max(dp(3.0f), textSize * 0.14f)
        val naturalUpperY = -(symAscent - upperBox.ascent * 0.35f)
        val maxAllowedUpperY = axisOffsetY - halfGap - upperBox.descent
        val upperOffsetY = min(naturalUpperY, maxAllowedUpperY)

        val naturalLowerY = symDescent - lowerBox.descent * 0.35f
        val minAllowedLowerY = axisOffsetY + halfGap + lowerBox.ascent
        val lowerOffsetY = max(naturalLowerY, minAllowedLowerY)

        // Expand integral height to gracefully frame tall bounds
        symAscent = max(symAscent, -upperOffsetY + upperBox.ascent * 0.45f)
        symDescent = max(symDescent, lowerOffsetY + lowerBox.descent * 0.45f)
        val symWidth = max(textSize * 0.50f, min(textSize * 0.78f, (symAscent + symDescent) * 0.28f))

        val boundsGapX = textSize * 0.05f
        val boundsWidth = max(upperBox.width, lowerBox.width)

        val exprGapX = textSize * 0.14f
        val dxGapX = textSize * 0.16f
        configureFont(textSize)
        val dWidth = textPaint.measureText("d")
        configureFont(textSize, italic = true)
        val xWidth = textPaint.measureText("x")

        val totalW = symWidth + boundsGapX + boundsWidth + exprGapX + exprBox.width + dxGapX + dWidth + xWidth + textSize * 0.08f
        val ascent = max(max(symAscent, exprBox.ascent), -upperOffsetY + upperBox.ascent + textSize * 0.04f)
        val descent = max(max(symDescent, exprBox.descent), lowerOffsetY + lowerBox.descent + textSize * 0.04f)

        return IntegBox(
            exprBox = exprBox,
            lowerBox = lowerBox,
            upperBox = upperBox,
            textSize = textSize,
            symWidth = symWidth,
            symAscent = symAscent,
            symDescent = symDescent,
            boundsGapX = boundsGapX,
            boundsWidth = boundsWidth,
            upperOffsetY = upperOffsetY,
            lowerOffsetY = lowerOffsetY,
            exprGapX = exprGapX,
            dxGapX = dxGapX,
            dWidth = dWidth,
            xWidth = xWidth,
            mainColor = defaultColor,
            opColor = if (mutedPalette) defaultColor else Theme.MATH_OP,
            varColor = if (mutedPalette) defaultColor else Theme.MATH_VAR,
            dColor = if (mutedPalette) defaultColor else Theme.TEXT_SECONDARY,
            width = totalW,
            ascent = ascent,
            descent = descent
        )
    }

    private fun measureBigOp(
        isProduct: Boolean,
        exprSlot: SlotNode,
        lowerSlot: SlotNode,
        upperSlot: SlotNode,
        textSize: Float,
        depth: Int,
        defaultColor: Int,
        mutedPalette: Boolean,
        includeGhostRoom: Boolean
    ): BigOpBox {
        val exprBox = measureSlot(exprSlot, textSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)
        val boundSize = max(minTextSizePx * 0.88f, textSize * 0.56f)
        val upperBox = measureSlot(upperSlot, boundSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)
        val lowerBox = measureSlot(lowerSlot, boundSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)

        configureFont(boundSize, italic = true)
        val xW = textPaint.measureText("x")
        textPaint.getFontMetrics(scratchFm)
        val xEqAsc = -scratchFm.ascent
        val xEqDesc = scratchFm.descent
        configureFont(boundSize)
        val eqW = textPaint.measureText("=")
        val xEqW = xW + eqW
        val xEqGap = textSize * 0.03f

        val lowerTotalW = xEqW + xEqGap + lowerBox.width
        val lowerAsc = max(xEqAsc, lowerBox.ascent)
        val lowerDesc = max(xEqDesc, lowerBox.descent)

        val axisHeight = textSize * 0.30f
        val halfH = max(textSize * 0.60f, min(textSize * 0.90f, exprBox.height * 0.44f))
        val symTopOffsetY = -(axisHeight + halfH)
        val symBottomOffsetY = -axisHeight + halfH
        val symH = symBottomOffsetY - symTopOffsetY
        val symW = symH * if (isProduct) 0.78f else 0.74f

        val boundGapY = max(dp(2.5f), textSize * 0.12f)
        val upperOffsetY = symTopOffsetY - boundGapY - upperBox.descent
        val lowerOffsetY = symBottomOffsetY + boundGapY + lowerAsc

        val opColW = max(symW, max(upperBox.width, lowerTotalW))
        val exprGapX = textSize * 0.18f
        val totalW = opColW + exprGapX + exprBox.width + textSize * 0.06f

        val (baseAsc, baseDesc) = lineMetrics(textSize)
        val ascent = max(max(baseAsc, exprBox.ascent), max(-symTopOffsetY, -upperOffsetY + upperBox.ascent) + textSize * 0.04f)
        val descent = max(max(baseDesc, exprBox.descent), max(symBottomOffsetY, lowerOffsetY + lowerDesc) + textSize * 0.04f)

        return BigOpBox(
            isProduct = isProduct,
            exprBox = exprBox,
            lowerBox = lowerBox,
            upperBox = upperBox,
            textSize = textSize,
            boundSize = boundSize,
            symWidth = symW,
            symTopOffsetY = symTopOffsetY,
            symBottomOffsetY = symBottomOffsetY,
            opColWidth = opColW,
            xWidth = xW,
            xEqWidth = xEqW,
            xEqGap = xEqGap,
            lowerTotalWidth = lowerTotalW,
            upperOffsetY = upperOffsetY,
            lowerOffsetY = lowerOffsetY,
            exprGapX = exprGapX,
            opColor = if (mutedPalette) defaultColor else Theme.MATH_OP,
            varColor = if (mutedPalette) defaultColor else Theme.MATH_VAR,
            width = totalW,
            ascent = ascent,
            descent = descent
        )
    }

    private fun measureAbs(
        node: MathNode.Abs,
        textSize: Float,
        depth: Int,
        defaultColor: Int,
        mutedPalette: Boolean,
        includeGhostRoom: Boolean
    ): AbsBox {
        val bodyBox = measureSlot(node.body, textSize, depth + 1, defaultColor, rightAlign = false, mutedPalette = mutedPalette, includeGhostRoom = includeGhostRoom)
        val (baseAsc, baseDesc) = lineMetrics(textSize)
        val padOuter = textSize * 0.07f
        val barStrokeW = max(dp(1.4f), textSize * 0.062f)
        val padInner = textSize * 0.14f
        val barSlotW = padOuter + barStrokeW + padInner
        val barTopOffsetY = -max(baseAsc, bodyBox.ascent + textSize * 0.04f)
        val barBottomOffsetY = max(baseDesc, bodyBox.descent + textSize * 0.04f)

        return AbsBox(
            bodyBox = bodyBox,
            textSize = textSize,
            padOuter = padOuter,
            barStrokeW = barStrokeW,
            padInner = padInner,
            barSlotW = barSlotW,
            barTopOffsetY = barTopOffsetY,
            barBottomOffsetY = barBottomOffsetY,
            color = defaultColor,
            width = barSlotW + bodyBox.width + barSlotW,
            ascent = -barTopOffsetY + textSize * 0.02f,
            descent = barBottomOffsetY + textSize * 0.02f
        )
    }

    // -------------------------------------------------------------------------
    // Caret target & SlotRect collection
    // -------------------------------------------------------------------------

    private fun collectTargets(
        box: SlotBox,
        originX: Float,
        baselineY: Float,
        targets: ArrayList<CaretTarget>,
        rects: ArrayList<SlotRect>
    ) {
        val slotId = box.slot.slotId
        if (slotId >= 0 && box.depth > 0) {
            rects.add(
                SlotRect(
                    slotId = slotId,
                    rect = RectF(
                        originX,
                        baselineY - box.ascent,
                        originX + box.width,
                        baselineY + box.descent
                    ),
                    depth = box.depth
                )
            )
        }

        if (box.slot.nodes.isEmpty()) {
            if (slotId >= 0) {
                val cx = if (box.isEmptyPlaceholder) originX + box.width * 0.5f else originX
                targets.add(
                    CaretTarget(
                        slotId = slotId,
                        offset = 0,
                        x = cx,
                        topY = baselineY - box.ascent,
                        bottomY = baselineY + box.descent,
                        depth = box.depth
                    )
                )
            }
            return
        }

        for (line in box.lines) {
            val lineX = originX + line.relX
            val lineBaseY = baselineY + line.relBaselineY
            val lineTop = lineBaseY - line.ascent
            val lineBot = lineBaseY + line.descent

            if (slotId >= 0) {
                targets.add(
                    CaretTarget(
                        slotId = slotId,
                        offset = line.startOffset,
                        x = lineX,
                        topY = lineTop,
                        bottomY = lineBot,
                        depth = box.depth
                    )
                )
            }

            for (entry in line.entries) {
                val childX = lineX + entry.relX
                collectChildTargets(entry.box, childX, lineBaseY, targets, rects)
                if (slotId >= 0) {
                    targets.add(
                        CaretTarget(
                            slotId = slotId,
                            offset = entry.nodeIndex + 1,
                            x = childX + entry.box.width,
                            topY = lineTop,
                            bottomY = lineBot,
                            depth = box.depth
                        )
                    )
                }
            }
        }
    }

    private fun collectChildTargets(
        box: MathBox,
        x: Float,
        baselineY: Float,
        targets: ArrayList<CaretTarget>,
        rects: ArrayList<SlotRect>
    ) {
        when (box) {
            is FracBox -> {
                val barCenterX = x + box.outerPad + box.barWidth * 0.5f
                collectTargets(
                    box.numBox,
                    barCenterX - box.numBox.width * 0.5f,
                    baselineY + box.numOffsetY,
                    targets,
                    rects
                )
                collectTargets(
                    box.denBox,
                    barCenterX - box.denBox.width * 0.5f,
                    baselineY + box.denOffsetY,
                    targets,
                    rects
                )
            }

            is SqrtBox -> {
                box.indexBox?.let { idx ->
                    val idxX = x + box.indexShiftX + box.hookWidth * 0.44f - idx.width
                    collectTargets(idx, max(x, idxX), baselineY + box.indexOffsetY, targets, rects)
                }
                collectTargets(
                    box.bodyBox,
                    x + box.indexShiftX + box.hookWidth,
                    baselineY,
                    targets,
                    rects
                )
            }

            is PowBox -> {
                collectTargets(box.baseBox, x, baselineY, targets, rects)
                collectTargets(
                    box.expBox,
                    x + box.baseBox.width + box.gap,
                    baselineY + box.expOffsetY,
                    targets,
                    rects
                )
            }

            is Pow10Box -> {
                val expX = x + box.padLeft + box.timesWidth + box.timesGap + box.tenWidth + box.expGap
                collectTargets(box.expBox, expX, baselineY + box.expOffsetY, targets, rects)
            }

            is LogNBox -> {
                val baseX = x + box.textSize * 0.04f + box.logWidth
                collectTargets(box.baseBox, baseX, baselineY + box.baseOffsetY, targets, rects)
                val argX = baseX + box.baseBox.width + box.textSize * 0.04f + box.parenW
                collectTargets(box.argBox, argX, baselineY, targets, rects)
            }

            is DerivBox -> {
                val exprX = x + box.dFracWidth + box.textSize * 0.08f + box.parenW
                collectTargets(box.exprBox, exprX, baselineY, targets, rects)
                val atX = exprX + box.exprBox.width + box.parenW + box.textSize * 0.14f + box.xEqWidth
                collectTargets(box.atBox, atX, baselineY + box.atOffsetY, targets, rects)
            }

            is IntegBox -> {
                val boundsX = x + box.symWidth + box.boundsGapX
                collectTargets(box.upperBox, boundsX, baselineY + box.upperOffsetY, targets, rects)
                collectTargets(box.lowerBox, boundsX, baselineY + box.lowerOffsetY, targets, rects)
                val exprX = boundsX + box.boundsWidth + box.exprGapX
                collectTargets(box.exprBox, exprX, baselineY, targets, rects)
            }

            is BigOpBox -> {
                val upperX = x + (box.opColWidth - box.upperBox.width) * 0.5f
                collectTargets(box.upperBox, upperX, baselineY + box.upperOffsetY, targets, rects)
                val lowerRowX = x + (box.opColWidth - box.lowerTotalWidth) * 0.5f
                val lowerSlotX = lowerRowX + box.xEqWidth + box.xEqGap
                collectTargets(box.lowerBox, lowerSlotX, baselineY + box.lowerOffsetY, targets, rects)
                val exprX = x + box.opColWidth + box.exprGapX
                collectTargets(box.exprBox, exprX, baselineY, targets, rects)
            }

            is AbsBox -> {
                collectTargets(box.bodyBox, x + box.barSlotW, baselineY, targets, rects)
            }

            else -> Unit
        }
    }

    // -------------------------------------------------------------------------
    // Rendering pass
    // -------------------------------------------------------------------------

    private fun drawSlot(
        canvas: Canvas,
        box: SlotBox,
        originX: Float,
        baselineY: Float,
        activeSlotId: Int,
        cursorSlotId: Int,
        cursorOffset: Int,
        depth: Int = 0
    ) {
        if (depth > 48) return
        if (box.isEmptyPlaceholder) {
            val isActive = activeSlotId >= 0 && activeSlotId == box.slot.slotId
            val inset = dp(1f)
            scratchRect.set(
                originX + inset,
                baselineY - box.ascent + inset,
                originX + box.width - inset,
                baselineY + box.descent - inset
            )
            val corner = box.textSize * 0.18f
            fillPaint.color = if (isActive) Theme.SLOT_ACTIVE_FILL else Theme.SLOT_IDLE_FILL
            canvas.drawRoundRect(scratchRect, corner, corner, fillPaint)

            slotStrokePaint.strokeWidth = dp(if (isActive) 1.5f else 1.2f)
            slotStrokePaint.color = if (isActive) Theme.SLOT_ACTIVE_STROKE else Theme.SLOT_IDLE_STROKE
            slotStrokePaint.pathEffect = if (isActive) null else dashEffect
            canvas.drawRoundRect(scratchRect, corner, corner, slotStrokePaint)
            return
        }

        val checkMatch = cursorSlotId >= 0 && cursorSlotId == box.slot.slotId && cursorOffset >= 0
        for (line in box.lines) {
            val lineX = originX + line.relX
            val lineBaseY = baselineY + line.relBaselineY

            var highlightOpenIdx = -1
            var highlightCloseIdx = -1
            if (checkMatch && line.parenPairs.isNotEmpty()) {
                var matched: ParenPair? = null
                val beforeNode = cursorOffset - 1
                for (p in line.parenPairs) {
                    if (p.openNodeIndex == beforeNode || p.closeNodeIndex == beforeNode) {
                        matched = p
                        break
                    }
                }
                if (matched == null) {
                    for (p in line.parenPairs) {
                        if (p.openNodeIndex == cursorOffset || p.closeNodeIndex == cursorOffset) {
                            matched = p
                            break
                        }
                    }
                }
                if (matched != null) {
                    highlightOpenIdx = matched.openEntryIdx
                    highlightCloseIdx = matched.closeEntryIdx
                }
            }

            for (idx in line.entries.indices) {
                val entry = line.entries[idx]
                val isHighlighted = idx == highlightOpenIdx || idx == highlightCloseIdx
                drawNodeBox(
                    canvas = canvas,
                    box = entry.box,
                    x = lineX + entry.relX,
                    baselineY = lineBaseY,
                    activeSlotId = activeSlotId,
                    cursorSlotId = cursorSlotId,
                    cursorOffset = cursorOffset,
                    highlightParen = isHighlighted,
                    depth = depth
                )
            }

            // Draw subtle muted ghost closing parentheses for unclosed openers while editing
            if (activeSlotId >= 0 && line.ghostParens.isNotEmpty()) {
                val ghostColor = Theme.withAlpha(Theme.TEXT_MUTED, if (Theme.IS_LIGHT) 135 else 115)
                var gx = lineX + line.contentEndX
                for (g in line.ghostParens) {
                    if (g.scaled) {
                        drawScaledParen(
                            canvas = canvas,
                            left = false,
                            x = gx,
                            width = g.width,
                            topY = lineBaseY + g.topY,
                            bottomY = lineBaseY + g.bottomY,
                            strokeW = max(dp(1.2f), g.textSize * 0.052f),
                            color = ghostColor
                        )
                    } else {
                        configureFont(g.textSize)
                        textPaint.color = ghostColor
                        canvas.drawText(")", gx, lineBaseY, textPaint)
                    }
                    gx += g.width
                }
            }
        }
    }

    private fun drawParenHighlightBg(canvas: Canvas, left: Float, top: Float, right: Float, bottom: Float) {
        val padX = dp(1.2f)
        val padY = dp(1.2f)
        scratchRect.set(left - padX, top - padY, right + padX, bottom + padY)
        fillPaint.color = Theme.withAlpha(Theme.ACCENT_PURPLE, if (Theme.IS_LIGHT) 38 else 52)
        canvas.drawRoundRect(scratchRect, dp(4f), dp(4f), fillPaint)
    }

    private fun drawNodeBox(
        canvas: Canvas,
        box: MathBox,
        x: Float,
        baselineY: Float,
        activeSlotId: Int,
        cursorSlotId: Int,
        cursorOffset: Int,
        highlightParen: Boolean,
        depth: Int
    ) {
        when (box) {
            is TextBox -> {
                if (highlightParen) {
                    drawParenHighlightBg(canvas, x, baselineY - box.ascent, x + box.width, baselineY + box.descent)
                }
                configureFont(box.textSize, italic = box.italic, bold = box.bold || highlightParen)
                textPaint.color = if (highlightParen) Theme.ACCENT_PURPLE else box.color
                val breaks = box.groupedBreaks
                if (breaks == null) {
                    canvas.drawText(box.text, x + box.padLeft, baselineY, textPaint)
                } else {
                    var cx = x + box.padLeft
                    var start = 0
                    for (b in breaks) {
                        canvas.drawText(box.text, start, b, cx, baselineY, textPaint)
                        cx += textPaint.measureText(box.text, start, b) + box.groupGap
                        start = b
                    }
                    canvas.drawText(box.text, start, box.text.length, cx, baselineY, textPaint)
                }
            }

            is ScaledParenBox -> {
                val topY = baselineY + box.topY
                val botY = baselineY + box.bottomY
                if (highlightParen) {
                    drawParenHighlightBg(canvas, x, topY, x + box.width, botY)
                }
                val baseStroke = max(dp(1.25f), box.textSize * 0.056f)
                drawScaledParen(
                    canvas = canvas,
                    left = box.left,
                    x = x,
                    width = box.width,
                    topY = topY,
                    bottomY = botY,
                    strokeW = if (highlightParen) baseStroke * 1.2f else baseStroke,
                    color = if (highlightParen) Theme.ACCENT_PURPLE else box.color
                )
            }

            is FuncBox -> {
                configureFont(box.textSize)
                textPaint.color = box.color
                canvas.drawText(box.prefix, x + box.padL, baselineY, textPaint)

                if (box.sup.isNotEmpty()) {
                    configureFont(box.supSize)
                    textPaint.color = box.supColor
                    canvas.drawText(box.sup, x + box.prefixW, baselineY - box.supLift, textPaint)
                }

                if (box.suffix.isNotEmpty()) {
                    val parenX = x + box.prefixW + box.supW
                    if (box.scaledParen) {
                        val topY = baselineY + box.parenTopY
                        val botY = baselineY + box.parenBottomY
                        if (highlightParen) {
                            drawParenHighlightBg(canvas, parenX, topY, parenX + box.suffixW, botY)
                        }
                        val baseStroke = max(dp(1.25f), box.textSize * 0.056f)
                        drawScaledParen(
                            canvas = canvas,
                            left = true,
                            x = parenX,
                            width = box.suffixW,
                            topY = topY,
                            bottomY = botY,
                            strokeW = if (highlightParen) baseStroke * 1.2f else baseStroke,
                            color = if (highlightParen) Theme.ACCENT_PURPLE else box.color
                        )
                    } else {
                        if (highlightParen) {
                            drawParenHighlightBg(
                                canvas,
                                parenX,
                                baselineY + box.parenTopY,
                                parenX + box.suffixW,
                                baselineY + box.parenBottomY
                            )
                        }
                        configureFont(box.textSize, bold = highlightParen)
                        textPaint.color = if (highlightParen) Theme.ACCENT_PURPLE else box.color
                        canvas.drawText(box.suffix, parenX, baselineY, textPaint)
                    }
                }
            }

            is ConstBox -> {
                configureFont(box.textSize, italic = box.italic)
                textPaint.color = box.color
                canvas.drawText(box.text, x, baselineY, textPaint)

                configureFont(box.subSize)
                textPaint.color = box.color
                canvas.drawText(box.sub, x + box.textW, baselineY + box.subDrop, textPaint)
            }

            is FracBox -> {
                val barLeft = x + box.outerPad
                val barRight = barLeft + box.barWidth
                val barCenterX = (barLeft + barRight) * 0.5f
                val barY = baselineY - box.axisHeight

                drawSlot(canvas, box.numBox, barCenterX - box.numBox.width * 0.5f, baselineY + box.numOffsetY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)
                drawSlot(canvas, box.denBox, barCenterX - box.denBox.width * 0.5f, baselineY + box.denOffsetY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)

                strokePaint.color = box.color
                strokePaint.strokeWidth = box.barThickness
                canvas.drawLine(barLeft, barY, barRight, barY, strokePaint)
            }

            is SqrtBox -> {
                box.indexBox?.let { idx ->
                    val idxX = max(x, x + box.indexShiftX + box.hookWidth * 0.44f - idx.width)
                    drawSlot(canvas, idx, idxX, baselineY + box.indexOffsetY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)
                }

                val rx = x + box.indexShiftX
                val topY = baselineY + box.topOffsetY
                val botY = baselineY + box.bottomOffsetY
                val midY = topY + (botY - topY) * 0.58f
                val bodyX = rx + box.hookWidth
                val endX = bodyX + box.bodyBox.width + box.rightPad

                scratchPath.reset()
                scratchPath.moveTo(rx + box.hookWidth * 0.04f, midY + box.textSize * 0.06f)
                scratchPath.lineTo(rx + box.hookWidth * 0.22f, midY)
                scratchPath.lineTo(rx + box.hookWidth * 0.46f, botY)
                scratchPath.lineTo(bodyX - box.strokeWidth * 0.25f, topY)
                scratchPath.lineTo(endX, topY)

                strokePaint.color = box.color
                strokePaint.strokeWidth = box.strokeWidth
                canvas.drawPath(scratchPath, strokePaint)

                drawSlot(canvas, box.bodyBox, bodyX, baselineY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)
            }

            is PowBox -> {
                drawSlot(canvas, box.baseBox, x, baselineY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)
                drawSlot(canvas, box.expBox, x + box.baseBox.width + box.gap, baselineY + box.expOffsetY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)
            }

            is Pow10Box -> {
                configureFont(box.textSize)
                val timesX = x + box.padLeft
                textPaint.color = box.opColor
                canvas.drawText("×", timesX, baselineY, textPaint)

                val tenX = timesX + box.timesWidth + box.timesGap
                textPaint.color = box.mainColor
                canvas.drawText("10", tenX, baselineY, textPaint)

                val expX = tenX + box.tenWidth + box.expGap
                drawSlot(canvas, box.expBox, expX, baselineY + box.expOffsetY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)
            }

            is LogNBox -> {
                configureFont(box.textSize)
                textPaint.color = box.color
                val logX = x + box.textSize * 0.04f
                canvas.drawText("log", logX, baselineY, textPaint)

                val baseX = logX + box.logWidth
                drawSlot(canvas, box.baseBox, baseX, baselineY + box.baseOffsetY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)

                val lpX = baseX + box.baseBox.width + box.textSize * 0.04f
                drawScaledParen(
                    canvas,
                    left = true,
                    x = lpX,
                    width = box.parenW,
                    topY = baselineY + box.argTopY,
                    bottomY = baselineY + box.argBottomY,
                    strokeW = max(dp(1.25f), box.textSize * 0.056f),
                    color = box.color
                )

                val argX = lpX + box.parenW
                drawSlot(canvas, box.argBox, argX, baselineY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)

                drawScaledParen(
                    canvas,
                    left = false,
                    x = argX + box.argBox.width,
                    width = box.parenW,
                    topY = baselineY + box.argTopY,
                    bottomY = baselineY + box.argBottomY,
                    strokeW = max(dp(1.25f), box.textSize * 0.056f),
                    color = box.color
                )
            }

            is DerivBox -> {
                val fracCenterX = x + box.dFracWidth * 0.5f
                val barY = baselineY + box.dBarOffsetY
                val strokeW = max(dp(1.25f), box.textSize * 0.056f)

                configureFont(box.dSize)
                textPaint.color = box.mainColor
                canvas.drawText("d", fracCenterX - box.dNumW * 0.5f, baselineY + box.dNumOffsetY, textPaint)

                val denX = fracCenterX - box.dDenW * 0.5f
                canvas.drawText("d", denX, baselineY + box.dDenOffsetY, textPaint)
                configureFont(box.dSize, italic = true)
                textPaint.color = box.varColor
                canvas.drawText("x", denX + box.dPrefixW, baselineY + box.dDenOffsetY, textPaint)

                strokePaint.color = box.mainColor
                strokePaint.strokeWidth = strokeW
                canvas.drawLine(x + box.textSize * 0.06f, barY, x + box.dFracWidth - box.textSize * 0.06f, barY, strokePaint)

                val lpX = x + box.dFracWidth + box.textSize * 0.08f
                val topY = baselineY + box.evalTopY
                val botY = baselineY + box.evalBottomY
                drawScaledParen(canvas, true, lpX, box.parenW, topY, botY, strokeW, box.mainColor)

                val exprX = lpX + box.parenW
                drawSlot(canvas, box.exprBox, exprX, baselineY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)

                val rpX = exprX + box.exprBox.width
                drawScaledParen(canvas, false, rpX, box.parenW, topY, botY, strokeW, box.mainColor)

                val barX = rpX + box.parenW + box.textSize * 0.07f
                strokePaint.color = box.opColor
                strokePaint.strokeWidth = strokeW
                canvas.drawLine(barX, topY, barX, botY, strokePaint)

                val xEqX = barX + box.textSize * 0.07f
                val atBaseY = baselineY + box.atOffsetY
                configureFont(box.atSize, italic = true)
                textPaint.color = box.varColor
                canvas.drawText("x", xEqX, atBaseY, textPaint)
                val xW = textPaint.measureText("x")
                configureFont(box.atSize)
                textPaint.color = box.opColor
                canvas.drawText("=", xEqX + xW, atBaseY, textPaint)

                drawSlot(canvas, box.atBox, xEqX + box.xEqWidth, atBaseY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)
            }

            is IntegBox -> {
                drawIntegralSymbol(
                    canvas,
                    x = x,
                    width = box.symWidth,
                    topY = baselineY - box.symAscent,
                    bottomY = baselineY + box.symDescent,
                    strokeW = max(dp(1.6f), box.textSize * 0.075f),
                    color = box.opColor
                )

                val boundsX = x + box.symWidth + box.boundsGapX
                drawSlot(canvas, box.upperBox, boundsX, baselineY + box.upperOffsetY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)
                drawSlot(canvas, box.lowerBox, boundsX, baselineY + box.lowerOffsetY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)

                val exprX = boundsX + box.boundsWidth + box.exprGapX
                drawSlot(canvas, box.exprBox, exprX, baselineY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)

                val dxX = exprX + box.exprBox.width + box.dxGapX
                configureFont(box.textSize)
                textPaint.color = box.dColor
                canvas.drawText("d", dxX, baselineY, textPaint)
                configureFont(box.textSize, italic = true)
                textPaint.color = box.varColor
                canvas.drawText("x", dxX + box.dWidth, baselineY, textPaint)
            }

            is BigOpBox -> {
                val symX = x + (box.opColWidth - box.symWidth) * 0.5f
                val symTopY = baselineY + box.symTopOffsetY
                val symBotY = baselineY + box.symBottomOffsetY
                val strokeW = max(dp(1.65f), box.textSize * 0.072f)
                if (box.isProduct) {
                    drawPiSymbol(canvas, symX, box.symWidth, symTopY, symBotY, strokeW, box.opColor)
                } else {
                    drawSigmaSymbol(canvas, symX, box.symWidth, symTopY, symBotY, strokeW, box.opColor)
                }

                // Upper bound centered above Σ / Π
                val upperX = x + (box.opColWidth - box.upperBox.width) * 0.5f
                drawSlot(canvas, box.upperBox, upperX, baselineY + box.upperOffsetY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)

                // Lower bound `x = <lower>` centered below Σ / Π
                val lowerRowX = x + (box.opColWidth - box.lowerTotalWidth) * 0.5f
                val lowerBaseY = baselineY + box.lowerOffsetY
                configureFont(box.boundSize, italic = true)
                textPaint.color = box.varColor
                canvas.drawText("x", lowerRowX, lowerBaseY, textPaint)
                configureFont(box.boundSize)
                textPaint.color = box.opColor
                canvas.drawText("=", lowerRowX + box.xWidth, lowerBaseY, textPaint)

                val lowerSlotX = lowerRowX + box.xEqWidth + box.xEqGap
                drawSlot(canvas, box.lowerBox, lowerSlotX, lowerBaseY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)

                // Expression to the right
                val exprX = x + box.opColWidth + box.exprGapX
                drawSlot(canvas, box.exprBox, exprX, baselineY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)
            }

            is AbsBox -> {
                val topY = baselineY + box.barTopOffsetY
                val botY = baselineY + box.barBottomOffsetY
                strokePaint.color = box.color
                strokePaint.strokeWidth = box.barStrokeW

                val leftBarX = x + box.padOuter + box.barStrokeW * 0.5f
                canvas.drawLine(leftBarX, topY, leftBarX, botY, strokePaint)

                val bodyX = x + box.barSlotW
                drawSlot(canvas, box.bodyBox, bodyX, baselineY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)

                val rightBarX = bodyX + box.bodyBox.width + box.padInner + box.barStrokeW * 0.5f
                strokePaint.color = box.color
                strokePaint.strokeWidth = box.barStrokeW
                canvas.drawLine(rightBarX, topY, rightBarX, botY, strokePaint)
            }

            is SlotBox -> drawSlot(canvas, box, x, baselineY, activeSlotId, cursorSlotId, cursorOffset, depth + 1)
        }
    }

    private fun drawScaledParen(
        canvas: Canvas,
        left: Boolean,
        x: Float,
        width: Float,
        topY: Float,
        bottomY: Float,
        strokeW: Float,
        color: Int
    ) {
        val h = bottomY - topY
        val pad = strokeW * 0.6f
        scratchPath.reset()
        if (left) {
            val rightX = x + width - pad
            val ctrlX = x + pad * 0.4f
            scratchPath.moveTo(rightX, topY + pad)
            scratchPath.cubicTo(
                ctrlX, topY + h * 0.25f,
                ctrlX, bottomY - h * 0.25f,
                rightX, bottomY - pad
            )
        } else {
            val leftX = x + pad
            val ctrlX = x + width - pad * 0.4f
            scratchPath.moveTo(leftX, topY + pad)
            scratchPath.cubicTo(
                ctrlX, topY + h * 0.25f,
                ctrlX, bottomY - h * 0.25f,
                leftX, bottomY - pad
            )
        }
        strokePaint.color = color
        strokePaint.strokeWidth = strokeW
        canvas.drawPath(scratchPath, strokePaint)
    }

    private fun drawIntegralSymbol(
        canvas: Canvas,
        x: Float,
        width: Float,
        topY: Float,
        bottomY: Float,
        strokeW: Float,
        color: Int
    ) {
        val h = bottomY - topY
        val cx = x + width * 0.50f
        scratchPath.reset()
        scratchPath.moveTo(x + width * 0.90f, topY + h * 0.06f)
        scratchPath.cubicTo(
            x + width * 0.62f, topY - h * 0.03f,
            cx + width * 0.10f, topY + h * 0.14f,
            cx, topY + h * 0.50f
        )
        scratchPath.cubicTo(
            cx - width * 0.10f, bottomY - h * 0.14f,
            x + width * 0.38f, bottomY + h * 0.03f,
            x + width * 0.10f, bottomY - h * 0.06f
        )
        strokePaint.color = color
        strokePaint.strokeWidth = strokeW
        canvas.drawPath(scratchPath, strokePaint)

        fillPaint.color = color
        val dotR = strokeW * 0.68f
        canvas.drawCircle(x + width * 0.90f, topY + h * 0.06f, dotR, fillPaint)
        canvas.drawCircle(x + width * 0.10f, bottomY - h * 0.06f, dotR, fillPaint)
    }

    private fun drawSigmaSymbol(
        canvas: Canvas,
        x: Float,
        width: Float,
        topY: Float,
        bottomY: Float,
        strokeW: Float,
        color: Int
    ) {
        val inset = strokeW * 0.55f
        val l = x + inset
        val r = x + width - inset
        val t = topY + inset
        val b = bottomY - inset
        val h = b - t
        val midY = (t + b) * 0.5f
        val serifH = h * 0.13f

        scratchPath.reset()
        scratchPath.moveTo(r, t + serifH)
        scratchPath.lineTo(r, t)
        scratchPath.lineTo(l, t)
        scratchPath.lineTo(l + (r - l) * 0.56f, midY)
        scratchPath.lineTo(l, b)
        scratchPath.lineTo(r, b)
        scratchPath.lineTo(r, b - serifH)

        strokePaint.color = color
        strokePaint.strokeWidth = strokeW
        canvas.drawPath(scratchPath, strokePaint)
    }

    private fun drawPiSymbol(
        canvas: Canvas,
        x: Float,
        width: Float,
        topY: Float,
        bottomY: Float,
        strokeW: Float,
        color: Int
    ) {
        val inset = strokeW * 0.55f
        val l = x + inset
        val r = x + width - inset
        val t = topY + inset
        val b = bottomY - inset
        val w = r - l
        val leftLegX = l + w * 0.22f
        val rightLegX = r - w * 0.22f
        val serifHalf = w * 0.12f

        scratchPath.reset()
        // Top bar
        scratchPath.moveTo(l, t)
        scratchPath.lineTo(r, t)
        // Left pillar + bottom serif
        scratchPath.moveTo(leftLegX, t)
        scratchPath.lineTo(leftLegX, b)
        scratchPath.moveTo(leftLegX - serifHalf, b)
        scratchPath.lineTo(leftLegX + serifHalf, b)
        // Right pillar + bottom serif
        scratchPath.moveTo(rightLegX, t)
        scratchPath.lineTo(rightLegX, b)
        scratchPath.moveTo(rightLegX - serifHalf, b)
        scratchPath.lineTo(rightLegX + serifHalf, b)

        strokePaint.color = color
        strokePaint.strokeWidth = strokeW
        canvas.drawPath(scratchPath, strokePaint)
    }
}
