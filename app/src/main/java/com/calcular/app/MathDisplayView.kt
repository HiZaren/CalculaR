package com.calcular.app

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.lang.ref.WeakReference
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

/**
 * Native Canvas 2D math expression display with:
 * - Exact 2D tap-to-place cursor (including entering edit mode from result/solutions view)
 * - Floating draggable purple teardrop handle with thumb offset & edge auto-scroll
 * - Smart direct scrub vs smooth viewport pan when expression overflows
 * - Battery-friendly ~530ms/480ms postDelayed blinking caret (pauses when hidden/backgrounded)
 * - Optional dynamic wrap-content height for SystemsModeView rows so fractions/handles never clip
 * - Overflow edge fades & wrapped/auto-scaled error state text
 */
class MathDisplayView(context: Context) : View(context) {

    companion object {
        private val WS_REGEX = Regex("\\s+")
    }

    var onSetCursor: ((slotId: Int, offset: Int) -> Unit)? = null
    var onLongPressPaste: ((rawX: Float, rawY: Float) -> Unit)? = null

    private val engine = MathLayoutEngine(context)
    private val density = context.resources.displayMetrics.density
    private val touchSlop = ViewConfiguration.get(context).scaledTouchSlop.toFloat()

    private var baseTextSizePx = Theme.sp(context, 25f)
    private var minAutoTextSizePx = Theme.sp(context, 16f)
    private var placeholderSizePx = Theme.sp(context, 17f)
    private val errorTitlePrefPx = Theme.sp(context, 18f)
    private val errorTitleMinPx = Theme.sp(context, 13f)
    private val errorSubPrefPx = Theme.sp(context, 12.5f)
    private val errorSubMinPx = Theme.sp(context, 9.5f)
    private val scratchFm = Paint.FontMetrics()
    private var contentPadX = Theme.dp(context, 14f)
    private var contentPadTop = Theme.dp(context, 8f)
    private var contentPadBottom = Theme.dp(context, 22f) // Room for floating teardrop handle

    var compactMode: Boolean = false
        set(value) {
            if (field != value) {
                field = value
                if (value) {
                    baseTextSizePx = Theme.sp(context, 20f)
                    minAutoTextSizePx = Theme.sp(context, 14.5f)
                    placeholderSizePx = Theme.sp(context, 14f)
                    contentPadX = Theme.dp(context, 10f)
                    contentPadTop = Theme.dp(context, 4f)
                    contentPadBottom = Theme.dp(context, 18f)
                } else {
                    baseTextSizePx = Theme.sp(context, 25f)
                    minAutoTextSizePx = Theme.sp(context, 16f)
                    placeholderSizePx = Theme.sp(context, 17f)
                    contentPadX = Theme.dp(context, 14f)
                    contentPadTop = Theme.dp(context, 8f)
                    contentPadBottom = Theme.dp(context, 22f)
                }
                recomputeLayout(ensureCursorVisible = true)
                requestLayout()
                invalidate()
            }
        }

    var wrapContentHeight: Boolean = false
        set(value) {
            if (field != value) {
                field = value
                lastWrappedHeight = -1
                recomputeLayout(ensureCursorVisible = true)
                requestLayout()
                invalidate()
            }
        }

    var placeholderText: String = ""
        set(value) {
            if (field != value) {
                field = value
                invalidate()
            }
        }

    private var currentSlot: SlotNode = SlotNode(0, emptyList())
    private var cursor: CursorState = CursorState()
    private var isError: Boolean = false
    private var errorMessage: String = ""

    private var layoutResult: MathLayoutResult? = null
    private var layoutOriginX = 0f
    private var layoutOriginY = 0f
    private var lastWrappedHeight = -1

    private var scrollOffsetX = 0f
    private var scrollOffsetY = 0f

    // Battery-friendly blinking caret (zero idle 120 Hz wakeups)
    private var caretOn = true
    private var blinkScheduled = false
    private val blinkRunnable = object : Runnable {
        override fun run() {
            blinkScheduled = false
            if (!shouldBlink()) return
            caretOn = !caretOn
            invalidate()
            scheduleNextBlink()
        }
    }

    // Touch / Drag state
    private enum class DragMode { NONE, PENDING, HANDLE_DRAG, DIRECT_SCRUB, PAN }
    private var dragMode = DragMode.NONE
    private var downX = 0f
    private var downY = 0f
    private var downRawX = 0f
    private var downRawY = 0f
    private var lastTouchX = 0f
    private var lastTouchY = 0f
    private var downScrollX = 0f
    private var downScrollY = 0f
    private var lastDispatchedSlot = -1
    private var lastDispatchedOffset = -1
    private var handleScreenX = -1000f
    private var handleScreenY = -1000f
    private var handleVisible = false
    private var didLongPress = false

    private val longPressPasteRunnable = Runnable {
        if (dragMode == DragMode.PENDING && onLongPressPaste != null) {
            didLongPress = true
            dragMode = DragMode.NONE
            Theme.performHaptic(this, HapticFeedbackConstants.LONG_PRESS)
            onLongPressPaste?.invoke(downRawX, downRawY)
        }
    }

    // Edge auto-scroll during handle drag
    private var autoScrollVelocityX = 0f
    private val autoScrollRunnable = object : Runnable {
        override fun run() {
            if (dragMode == DragMode.HANDLE_DRAG && abs(autoScrollVelocityX) > 0.1f) {
                val prev = scrollOffsetX
                val next = clampScrollX(prev + autoScrollVelocityX)
                scrollOffsetX = next
                if (abs(next - prev) < 0.05f) {
                    autoScrollVelocityX = 0f
                    return
                }
                scrubAtTouch(lastTouchX, lastTouchY, withThumbOffset = true)
                invalidate()
                postOnAnimation(this)
            }
        }
    }

    // Paints
    private val caretPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
        color = Theme.ACCENT_PURPLE
    }
    private val handleFillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
        color = Theme.ACCENT_PURPLE
    }
    private val handleHaloPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(1.5f)
        color = Theme.DISPLAY_CARD
    }
    private val handleDotPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
        color = 0x66FFFFFF
    }
    private val placeholderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = AppFonts.sansRegular
        color = Theme.TEXT_MUTED
    }
    private val statusTitlePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = AppFonts.sansSemiBold
        textAlign = Paint.Align.CENTER
    }
    private val statusSubPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = AppFonts.sansRegular
        textAlign = Paint.Align.CENTER
    }
    private val fadePaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val teardropPath = Path()
    private val caretRect = RectF()
    private var leftFadeShader: LinearGradient? = null
    private var rightFadeShader: LinearGradient? = null
    private val fadeWidth = dp(22f)

    // Cached wrapped error text to avoid per-frame allocations
    private var cachedErrorKey: String = ""
    private var cachedErrorMaxW: Float = -1f
    private var cachedErrorTitleSize: Float = 0f
    private var cachedErrorTitleLines: List<String> = emptyList()
    private var cachedErrorSubSize: Float = 0f
    private var cachedErrorSubLines: List<String> = emptyList()

    private fun dp(v: Float): Float = v * density

    private fun shouldBlink(): Boolean =
        isAttachedToWindow &&
            visibility == VISIBLE &&
            isShown &&
            windowVisibility == VISIBLE &&
            cursor.visible &&
            !isError &&
            dragMode != DragMode.HANDLE_DRAG &&
            dragMode != DragMode.DIRECT_SCRUB

    private fun scheduleNextBlink() {
        if (blinkScheduled || !shouldBlink()) return
        blinkScheduled = true
        postDelayed(blinkRunnable, if (caretOn) 530L else 480L)
    }

    private fun stopBlink() {
        if (blinkScheduled) {
            removeCallbacks(blinkRunnable)
            blinkScheduled = false
        }
    }

    private fun updateBlinkState(resetSolid: Boolean = false) {
        if (resetSolid) {
            caretOn = true
            stopBlink()
        }
        if (shouldBlink()) {
            scheduleNextBlink()
        } else {
            stopBlink()
        }
    }

    fun applyTheme() {
        engine.refreshTheme()
        caretPaint.color = Theme.ACCENT_PURPLE
        handleFillPaint.color = Theme.ACCENT_PURPLE
        handleHaloPaint.color = Theme.DISPLAY_CARD
        handleDotPaint.color = if (Theme.IS_LIGHT) 0x88FFFFFF.toInt() else 0x66FFFFFF
        placeholderPaint.color = Theme.TEXT_MUTED
        rebuildFadeShaders(width)
        recomputeLayout(ensureCursorVisible = false)
        invalidate()
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        updateBlinkState(resetSolid = true)
    }

    override fun onDetachedFromWindow() {
        stopBlink()
        removeCallbacks(autoScrollRunnable)
        removeCallbacks(longPressPasteRunnable)
        super.onDetachedFromWindow()
    }

    override fun onWindowVisibilityChanged(visibility: Int) {
        super.onWindowVisibilityChanged(visibility)
        updateBlinkState(resetSolid = visibility == VISIBLE)
    }

    override fun onVisibilityChanged(changedView: View, visibility: Int) {
        super.onVisibilityChanged(changedView, visibility)
        updateBlinkState(resetSolid = visibility == VISIBLE && isShown)
    }

    fun updateState(state: EngineState) {
        if (state.inputSlot == currentSlot &&
            state.cursor == cursor &&
            state.isError == isError &&
            state.errorMessage == errorMessage
        ) {
            return
        }
        val cursorChanged = state.cursor != cursor
        val errorChanged = state.isError != isError || state.errorMessage != errorMessage
        currentSlot = state.inputSlot
        cursor = state.cursor
        isError = state.isError
        errorMessage = state.errorMessage
        contentDescription = when {
            isError -> "Error: $errorMessage"
            currentSlot.nodes.isEmpty() -> "Expresión vacía"
            else -> "Expresión matemática"
        }

        if (errorChanged) {
            cachedErrorMaxW = -1f
        }
        recomputeLayout(ensureCursorVisible = cursorChanged || dragMode == DragMode.NONE)
        updateBlinkState(resetSolid = cursorChanged || errorChanged)
        invalidate()
    }

    fun updateSlot(slot: SlotNode, cursorState: CursorState) {
        if (slot == currentSlot && cursorState == cursor && !isError && errorMessage.isEmpty()) {
            return
        }
        val cursorChanged = cursorState != cursor
        currentSlot = slot
        cursor = cursorState
        isError = false
        errorMessage = ""
        contentDescription = if (currentSlot.nodes.isEmpty()) "Expresión vacía" else "Expresión matemática"

        recomputeLayout(ensureCursorVisible = cursorChanged || dragMode == DragMode.NONE)
        updateBlinkState(resetSolid = cursorChanged)
        invalidate()
    }

    private fun resetBlinkSolid() {
        updateBlinkState(resetSolid = true)
    }

    private fun rebuildFadeShaders(w: Int) {
        if (w <= 0) return
        leftFadeShader = LinearGradient(
            0f, 0f, fadeWidth, 0f,
            Theme.DISPLAY_CARD, Color.TRANSPARENT, Shader.TileMode.CLAMP
        )
        rightFadeShader = LinearGradient(
            w - fadeWidth, 0f, w.toFloat(), 0f,
            Color.TRANSPARENT, Theme.DISPLAY_CARD, Shader.TileMode.CLAMP
        )
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        if (!wrapContentHeight) {
            super.onMeasure(widthMeasureSpec, heightMeasureSpec)
            return
        }
        val measuredW = getDefaultSize(suggestedMinimumWidth, widthMeasureSpec)
        val res = layoutResult ?: computeLayoutResult().also { layoutResult = it }
        val naturalH = computeWrappedHeightPx(res)
        lastWrappedHeight = naturalH
        val measuredH = resolveSize(naturalH, heightMeasureSpec)
        setMeasuredDimension(measuredW, measuredH)
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        rebuildFadeShaders(w)
        recomputeLayout(ensureCursorVisible = true)
    }

    private fun computeWrappedHeightPx(res: MathLayoutResult): Int {
        val minH = dp(46f)
        val maxH = dp(116f)
        return (res.height + contentPadTop + contentPadBottom).coerceIn(minH, maxH).toInt()
    }

    private fun computeLayoutResult(): MathLayoutResult {
        val availH = if (wrapContentHeight) {
            max(dp(34f), dp(116f) - contentPadTop - contentPadBottom)
        } else {
            max(dp(34f), height - contentPadTop - contentPadBottom)
        }
        var chosenSize = baseTextSizePx
        var res = engine.layout(currentSlot, chosenSize, Theme.TEXT_PRIMARY, rightAlign = false, recordTargets = true)

        val shouldShrink = if (wrapContentHeight) {
            res.height > availH
        } else {
            height > 0 && res.height > availH
        }
        if (shouldShrink) {
            val ratio = (availH / res.height).coerceIn(0.64f, 1f)
            chosenSize = max(minAutoTextSizePx, baseTextSizePx * ratio)
            res = engine.layout(currentSlot, chosenSize, Theme.TEXT_PRIMARY, rightAlign = false, recordTargets = true)
        }
        return res
    }

    private fun recomputeLayout(ensureCursorVisible: Boolean) {
        val res = computeLayoutResult()
        layoutResult = res
        layoutOriginX = contentPadX

        val effectiveH = if (wrapContentHeight) {
            val desired = computeWrappedHeightPx(res)
            if (desired != lastWrappedHeight) {
                lastWrappedHeight = desired
                requestLayout()
            }
            if (height > 0) height.toFloat() else desired.toFloat()
        } else {
            height.toFloat()
        }

        val availH = max(dp(34f), effectiveH - contentPadTop - contentPadBottom)
        val verticalSlack = availH - res.height
        layoutOriginY = if (verticalSlack > 0f) {
            contentPadTop + verticalSlack * 0.45f
        } else {
            contentPadTop
        }

        if (ensureCursorVisible && cursor.visible && !isError) {
            scrollCursorIntoView(res)
        } else {
            scrollOffsetX = clampScrollX(scrollOffsetX)
            scrollOffsetY = clampScrollY(scrollOffsetY)
        }
    }

    private fun maxScrollX(): Float {
        val res = layoutResult ?: return 0f
        val contentW = res.width + contentPadX * 2f + dp(12f)
        return max(0f, contentW - width.toFloat())
    }

    private fun maxScrollY(): Float {
        val res = layoutResult ?: return 0f
        val contentH = res.height + contentPadTop + contentPadBottom
        return max(0f, contentH - height.toFloat())
    }

    private fun clampScrollX(v: Float): Float = v.coerceIn(0f, maxScrollX())
    private fun clampScrollY(v: Float): Float = v.coerceIn(0f, maxScrollY())

    private fun scrollCursorIntoView(res: MathLayoutResult) {
        if (width <= 0 || height <= 0) return
        val target = res.findCaret(cursor.slotId, cursor.offset) ?: return
        val caretContentX = layoutOriginX + target.x
        val marginX = dp(32f)

        if (caretContentX - scrollOffsetX > width - marginX) {
            scrollOffsetX = caretContentX - (width - marginX)
        } else if (caretContentX - scrollOffsetX < marginX) {
            scrollOffsetX = caretContentX - marginX
        }
        scrollOffsetX = clampScrollX(scrollOffsetX)

        val caretTop = layoutOriginY + target.topY
        val caretBot = layoutOriginY + target.bottomY + dp(18f)
        if (caretBot - scrollOffsetY > height - dp(6f)) {
            scrollOffsetY = caretBot - (height - dp(6f))
        } else if (caretTop - scrollOffsetY < dp(6f)) {
            scrollOffsetY = caretTop - dp(6f)
        }
        scrollOffsetY = clampScrollY(scrollOffsetY)
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return

        handleVisible = false

        if (isError) {
            drawErrorState(canvas, w, h)
            return
        }

        if (currentSlot.nodes.isEmpty() && !cursor.visible && placeholderText.isNotEmpty()) {
            placeholderPaint.color = Theme.TEXT_MUTED
            placeholderPaint.textSize = placeholderSizePx
            placeholderPaint.getFontMetrics(scratchFm)
            val py = h * 0.5f - (scratchFm.ascent + scratchFm.descent) * 0.5f
            canvas.drawText(placeholderText, contentPadX, py, placeholderPaint)
            return
        }

        val res = layoutResult ?: return
        val drawX = layoutOriginX - scrollOffsetX
        val drawY = layoutOriginY - scrollOffsetY
        val activeSlotId = if (cursor.visible) cursor.slotId else -1
        val cursorOffset = if (cursor.visible) cursor.offset else -1

        canvas.save()
        canvas.clipRect(0f, 0f, w, h)
        engine.draw(
            canvas = canvas,
            result = res,
            originX = drawX,
            originY = drawY,
            activeSlotId = activeSlotId,
            cursorSlotId = activeSlotId,
            cursorOffset = cursorOffset
        )

        handleVisible = false
        if (cursor.visible) {
            val caret = res.findCaret(cursor.slotId, cursor.offset)
            if (caret != null) {
                val cx = drawX + caret.x
                val topY = drawY + caret.topY
                val botY = drawY + caret.bottomY
                val barW = dp(2.3f)
                val showSolid = dragMode == DragMode.HANDLE_DRAG ||
                    dragMode == DragMode.DIRECT_SCRUB ||
                    caretOn

                if (showSolid) {
                    caretPaint.color = Theme.ACCENT_PURPLE
                    caretPaint.alpha = 255
                    caretRect.set(cx - barW * 0.5f, topY, cx + barW * 0.5f, botY)
                    canvas.drawRoundRect(caretRect, barW * 0.5f, barW * 0.5f, caretPaint)
                }

                if (cx in -dp(4f)..(w + dp(4f)) && botY in -dp(4f)..(h + dp(4f))) {
                    drawTeardropHandle(canvas, cx, botY + dp(2f), dragging = dragMode == DragMode.HANDLE_DRAG)
                }
            }
        }
        canvas.restore()

        val maxSX = maxScrollX()
        if (scrollOffsetX > 1f) {
            leftFadeShader?.let {
                fadePaint.shader = it
                canvas.drawRect(0f, 0f, fadeWidth, h, fadePaint)
            }
        }
        if (maxSX - scrollOffsetX > 1f) {
            rightFadeShader?.let {
                fadePaint.shader = it
                canvas.drawRect(w - fadeWidth, 0f, w, h, fadePaint)
            }
        }
    }

    private fun drawErrorState(canvas: Canvas, w: Float, h: Float) {
        val msg = errorMessage.ifEmpty { "Error de cálculo" }
        val subtitle = "Toca aquí para corregir · AC borra"
        val maxW = max(dp(80f), w - dp(28f))

        if (cachedErrorKey != msg || abs(cachedErrorMaxW - maxW) > 1f) {
            cachedErrorKey = msg
            cachedErrorMaxW = maxW

            val (tSize, tLines) = fitAndWrapText(
                text = msg,
                paint = statusTitlePaint,
                maxWidth = maxW,
                preferredSizePx = errorTitlePrefPx,
                minSizePx = errorTitleMinPx,
                maxLines = 2
            )
            cachedErrorTitleSize = tSize
            cachedErrorTitleLines = tLines

            val (sSize, sLines) = fitAndWrapText(
                text = subtitle,
                paint = statusSubPaint,
                maxWidth = maxW,
                preferredSizePx = errorSubPrefPx,
                minSizePx = errorSubMinPx,
                maxLines = 2
            )
            cachedErrorSubSize = sSize
            cachedErrorSubLines = sLines
        }

        statusTitlePaint.color = Theme.ERROR_TEXT
        statusTitlePaint.textSize = cachedErrorTitleSize
        statusTitlePaint.getFontMetrics(scratchFm)
        val titleAscent = scratchFm.ascent
        val titleLineH = (scratchFm.descent - titleAscent) * 1.12f

        statusSubPaint.color = Theme.ERROR_SUB
        statusSubPaint.alpha = 225
        statusSubPaint.textSize = cachedErrorSubSize
        statusSubPaint.getFontMetrics(scratchFm)
        val subAscent = scratchFm.ascent
        val subLineH = (scratchFm.descent - subAscent) * 1.15f

        val blockGap = dp(6f)
        val totalH = cachedErrorTitleLines.size * titleLineH + blockGap + cachedErrorSubLines.size * subLineH
        var curTop = (h - totalH) * 0.5f

        for (line in cachedErrorTitleLines) {
            canvas.drawText(line, w * 0.5f, curTop - titleAscent, statusTitlePaint)
            curTop += titleLineH
        }
        curTop += blockGap
        for (line in cachedErrorSubLines) {
            canvas.drawText(line, w * 0.5f, curTop - subAscent, statusSubPaint)
            curTop += subLineH
        }
    }

    private fun fitAndWrapText(
        text: String,
        paint: Paint,
        maxWidth: Float,
        preferredSizePx: Float,
        minSizePx: Float,
        maxLines: Int
    ): Pair<Float, List<String>> {
        paint.textSize = preferredSizePx
        if (paint.measureText(text) <= maxWidth) {
            return preferredSizePx to listOf(text)
        }

        // Try modest scale-down to keep single line when close
        val singleLineSize = preferredSizePx * (maxWidth / max(1f, paint.measureText(text)))
        if (singleLineSize >= preferredSizePx * 0.80f && singleLineSize >= minSizePx) {
            return singleLineSize to listOf(text)
        }

        // Word-wrap into up to maxLines, shrinking if still wider than maxWidth
        var size = preferredSizePx
        while (size >= minSizePx) {
            paint.textSize = size
            val lines = wrapWords(text, paint, maxWidth, maxLines)
            val widest = lines.maxOfOrNull { paint.measureText(it) } ?: 0f
            if (widest <= maxWidth) {
                return size to lines
            }
            size *= 0.90f
        }
        paint.textSize = minSizePx
        val finalLines = wrapWords(text, paint, maxWidth, maxLines)
        val widest = finalLines.maxOfOrNull { paint.measureText(it) } ?: 0f
        val clampedSize = if (widest > maxWidth && widest > 1f) minSizePx * (maxWidth / widest) else minSizePx
        return clampedSize to finalLines
    }

    private fun wrapWords(text: String, paint: Paint, maxWidth: Float, maxLines: Int): List<String> {
        val words = text.trim().split(WS_REGEX).filter { it.isNotEmpty() }
        if (words.isEmpty()) return listOf(text)
        val lines = ArrayList<String>(maxLines)
        var current = StringBuilder(words[0])
        for (i in 1 until words.size) {
            val candidate = "$current ${words[i]}"
            if (paint.measureText(candidate) <= maxWidth || lines.size >= maxLines - 1) {
                current.append(' ').append(words[i])
            } else {
                lines.add(current.toString())
                current = StringBuilder(words[i])
            }
        }
        lines.add(current.toString())
        return lines
    }

    private fun drawTeardropHandle(canvas: Canvas, tipX: Float, tipY: Float, dragging: Boolean) {
        val scale = if (dragging) 1.22f else 1.0f
        val r = dp(if (compactMode) 6.0f else 7.0f) * scale
        val maxTipY = max(dp(2f), height - r * 2.15f - dp(2f))
        val clampedTipY = tipY.coerceIn(dp(2f), maxTipY)
        val centerY = clampedTipY + r * 1.15f

        handleScreenX = tipX
        handleScreenY = centerY
        handleVisible = true

        teardropPath.reset()
        teardropPath.moveTo(tipX, clampedTipY)
        teardropPath.cubicTo(
            tipX + r * 0.65f, clampedTipY + r * 0.42f,
            tipX + r * 1.08f, centerY - r * 0.15f,
            tipX + r, centerY + r * 0.12f
        )
        teardropPath.cubicTo(
            tipX + r * 0.92f, centerY + r * 0.95f,
            tipX - r * 0.92f, centerY + r * 0.95f,
            tipX - r, centerY + r * 0.12f
        )
        teardropPath.cubicTo(
            tipX - r * 1.08f, centerY - r * 0.15f,
            tipX - r * 0.65f, clampedTipY + r * 0.42f,
            tipX, clampedTipY
        )
        teardropPath.close()

        handleFillPaint.color = if (dragging) {
            Theme.blend(Theme.ACCENT_PURPLE, if (Theme.IS_LIGHT) Color.BLACK else Color.WHITE, 0.22f)
        } else {
            Theme.ACCENT_PURPLE
        }
        handleHaloPaint.color = Theme.DISPLAY_CARD
        canvas.drawPath(teardropPath, handleFillPaint)
        canvas.drawPath(teardropPath, handleHaloPaint)
        canvas.drawCircle(tipX, centerY + r * 0.08f, r * 0.28f, handleDotPaint)
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (isError) {
            if (event.actionMasked == MotionEvent.ACTION_DOWN) return true
            if (event.actionMasked == MotionEvent.ACTION_UP) {
                Theme.performHaptic(this, HapticFeedbackConstants.CLOCK_TICK)
                onSetCursor?.invoke(cursor.slotId, cursor.offset)
                return true
            }
            return true
        }
        val res = layoutResult ?: return false

        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                didLongPress = false
                downX = event.x
                downY = event.y
                downRawX = event.rawX
                downRawY = event.rawY
                lastTouchX = event.x
                lastTouchY = event.y
                downScrollX = scrollOffsetX
                downScrollY = scrollOffsetY
                lastDispatchedSlot = cursor.slotId
                lastDispatchedOffset = cursor.offset
                autoScrollVelocityX = 0f
                removeCallbacks(autoScrollRunnable)
                removeCallbacks(longPressPasteRunnable)

                val onHandle = handleVisible &&
                    hypot(event.x - handleScreenX, event.y - handleScreenY) <= dp(24f)

                if (onHandle) {
                    parent?.requestDisallowInterceptTouchEvent(true)
                    dragMode = DragMode.HANDLE_DRAG
                    Theme.performHaptic(this, HapticFeedbackConstants.CLOCK_TICK)
                    resetBlinkSolid()
                    invalidate()
                } else {
                    if (!compactMode) {
                        parent?.requestDisallowInterceptTouchEvent(true)
                    }
                    dragMode = DragMode.PENDING
                    if (onLongPressPaste != null) {
                        postDelayed(longPressPasteRunnable, 480L)
                    }
                }
                return true
            }

            MotionEvent.ACTION_MOVE -> {
                if (didLongPress) return true
                lastTouchX = event.x
                lastTouchY = event.y
                val dx = event.x - downX
                val dy = event.y - downY

                if (dragMode == DragMode.PENDING && hypot(dx, dy) > touchSlop) {
                    removeCallbacks(longPressPasteRunnable)
                    if (compactMode && abs(dy) > abs(dx) * 1.15f) {
                        dragMode = DragMode.NONE
                        parent?.requestDisallowInterceptTouchEvent(false)
                        return false
                    }
                    parent?.requestDisallowInterceptTouchEvent(true)
                    val canPan = maxScrollX() > 2f || maxScrollY() > 2f
                    val nearCaret = handleVisible &&
                        hypot(downX - handleScreenX, downY - (handleScreenY - dp(16f))) <= dp(30f)

                    dragMode = if (!canPan || nearCaret) {
                        DragMode.DIRECT_SCRUB
                    } else {
                        DragMode.PAN
                    }
                    if (dragMode == DragMode.DIRECT_SCRUB) {
                        resetBlinkSolid()
                    }
                }

                when (dragMode) {
                    DragMode.HANDLE_DRAG -> {
                        scrubAtTouch(event.x, event.y, withThumbOffset = true)
                        updateEdgeAutoScroll(event.x)
                    }

                    DragMode.DIRECT_SCRUB -> {
                        scrubAtTouch(event.x, event.y, withThumbOffset = false)
                    }

                    DragMode.PAN -> {
                        scrollOffsetX = clampScrollX(downScrollX - dx)
                        scrollOffsetY = clampScrollY(downScrollY - dy)
                        invalidate()
                    }

                    else -> Unit
                }
                return true
            }

            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                removeCallbacks(autoScrollRunnable)
                removeCallbacks(longPressPasteRunnable)
                autoScrollVelocityX = 0f
                if (event.actionMasked == MotionEvent.ACTION_UP && !didLongPress && dragMode == DragMode.PENDING) {
                    val contentX = event.x - (layoutOriginX - scrollOffsetX)
                    val contentY = event.y - (layoutOriginY - scrollOffsetY)
                    val hit = res.hitTest(contentX, contentY)
                    if (hit != null) {
                        Theme.performHaptic(this, HapticFeedbackConstants.CLOCK_TICK)
                        onSetCursor?.invoke(hit.slotId, hit.offset)
                    } else if (compactMode && currentSlot.slotId >= 0) {
                        Theme.performHaptic(this, HapticFeedbackConstants.CLOCK_TICK)
                        onSetCursor?.invoke(currentSlot.slotId, currentSlot.nodes.size)
                    }
                }
                dragMode = DragMode.NONE
                didLongPress = false
                updateBlinkState(resetSolid = true)
                invalidate()
                return true
            }
        }
        return super.onTouchEvent(event)
    }

    private fun scrubAtTouch(screenX: Float, screenY: Float, withThumbOffset: Boolean) {
        val res = layoutResult ?: return
        val yAdjust = if (withThumbOffset) dp(26f) else 0f
        val contentX = screenX - (layoutOriginX - scrollOffsetX)
        val contentY = (screenY - yAdjust) - (layoutOriginY - scrollOffsetY)
        val hit = res.hitTest(contentX, contentY) ?: return

        if (hit.slotId != lastDispatchedSlot || hit.offset != lastDispatchedOffset) {
            lastDispatchedSlot = hit.slotId
            lastDispatchedOffset = hit.offset
            Theme.performHaptic(this, HapticFeedbackConstants.CLOCK_TICK)
            onSetCursor?.invoke(hit.slotId, hit.offset)
        }
    }

    private fun updateEdgeAutoScroll(screenX: Float) {
        val edgeZone = dp(30f)
        val maxSpeed = dp(7.5f)
        val newVel = when {
            screenX < edgeZone && scrollOffsetX > 0f -> -maxSpeed * ((edgeZone - screenX) / edgeZone).coerceIn(0f, 1f)
            screenX > width - edgeZone && scrollOffsetX < maxScrollX() -> maxSpeed * ((screenX - (width - edgeZone)) / edgeZone).coerceIn(0f, 1f)
            else -> 0f
        }
        val wasScrolling = abs(autoScrollVelocityX) > 0.1f
        autoScrollVelocityX = newVel
        if (abs(newVel) > 0.1f && !wasScrolling) {
            postOnAnimation(autoScrollRunnable)
        } else if (abs(newVel) <= 0.1f && wasScrolling) {
            removeCallbacks(autoScrollRunnable)
        }
    }
}

/**
 * Right-aligned native 2D result row supporting:
 * 1. Full high-contrast result with tap-to-copy, copy icon, horizontal pan, and S<=>D chip.
 * 2. Instant Live Preview while typing (`cursor.visible && hasPreview`), rendered at ~82% scale
 *    in sleek muted `Theme.TEXT_PREVIEW`.
 */
class MathResultView(context: Context) : View(context) {

    var onCopyResult: ((String) -> Unit)? = null
    var onLongPressCopy: ((plain: String, latex: String, typst: String) -> Unit)? = null
    var onToggleSd: (() -> Unit)? = null
    var onTogglePolar: (() -> Unit)? = null

    private val engine = MathLayoutEngine(context)
    private val density = context.resources.displayMetrics.density
    private val touchSlop = ViewConfiguration.get(context).scaledTouchSlop.toFloat()

    private val baseTextSizePx = Theme.sp(context, 24f)
    private val previewTextSizePx = baseTextSizePx * 0.82f
    private val minTextSizePx = Theme.sp(context, 15f)

    private var activeSlot: SlotNode = SlotNode.EMPTY
    private var outputCopyText: String = ""
    private var outputCopyLatex: String = ""
    private var outputCopyTypst: String = ""
    private var showingFinalResult: Boolean = false
    private var showingPreview: Boolean = false
    private var isFractionOutput: Boolean = false
    private var isCmplxMode: Boolean = false
    private var isPolarOutput: Boolean = false
    private var isFactOutput: Boolean = false
    private var isShiftActive: Boolean = false

    private var layoutResult: MathLayoutResult? = null
    private var scrollXOffset = 0f

    private val sdChipRect = RectF()
    private var sdChipVisible = false
    private var sdChipPressed = false
    private var sdSwipedUp = false
    private var sdDidShift = false
    private var rowPressed = false

    private var downX = 0f
    private var downY = 0f
    private var downScrollX = 0f
    private var panning = false
    private var downInSd = false
    private var didLongPress = false

    private val sdLongPressRunnable = Runnable {
        if (downInSd && isCmplxMode && !sdSwipedUp && showingFinalResult && outputCopyText.isNotEmpty()) {
            sdDidShift = true
            sdChipPressed = false
            Theme.performHaptic(this, HapticFeedbackConstants.LONG_PRESS)
            invalidate()
            onToggleSd?.invoke()
        }
    }

    private val longPressCopyRunnable = Runnable {
        if (rowPressed && !downInSd && !panning && showingFinalResult && outputCopyText.isNotEmpty() && onLongPressCopy != null) {
            didLongPress = true
            rowPressed = false
            Theme.performHaptic(this, HapticFeedbackConstants.LONG_PRESS)
            invalidate()
            onLongPressCopy?.invoke(
                outputCopyText,
                outputCopyLatex,
                outputCopyTypst
            )
        }
    }

    private val chipBgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val chipStrokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(1f)
    }
    private val chipTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = AppFonts.sansSemiBold
        textAlign = Paint.Align.CENTER
        textSize = Theme.sp(context, 10.5f)
    }
    private val scratchFm = Paint.FontMetrics()
    private val chipHintPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = AppFonts.sansBold
        textAlign = Paint.Align.CENTER
        textSize = Theme.sp(context, 7.6f)
    }
    private val pressOverlayPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
        color = Theme.withAlpha(Theme.ACCENT_PURPLE, 0x18)
    }
    private val scratchRect = RectF()

    private fun dp(v: Float): Float = v * density

    fun applyTheme() {
        engine.refreshTheme()
        pressOverlayPaint.color = Theme.withAlpha(Theme.ACCENT_PURPLE, if (Theme.IS_LIGHT) 0x16 else 0x1A)
        recomputeLayout()
        invalidate()
    }

    override fun onDetachedFromWindow() {
        removeCallbacks(longPressCopyRunnable)
        removeCallbacks(sdLongPressRunnable)
        super.onDetachedFromWindow()
    }

    fun updateState(state: EngineState) {
        isCmplxMode = state.indicators.cmplx
        isShiftActive = state.indicators.shift
        if (state.isError || state.hasEquationOutput) {
            showingFinalResult = false
            showingPreview = false
            activeSlot = SlotNode.EMPTY
            outputCopyText = ""
            outputCopyLatex = ""
            outputCopyTypst = ""
            isFractionOutput = false
            isPolarOutput = false
            isFactOutput = false
        } else if (state.cursor.visible && state.hasPreview && state.previewSlot.nodes.isNotEmpty()) {
            showingFinalResult = false
            showingPreview = true
            activeSlot = state.previewSlot
            outputCopyText = ""
            outputCopyLatex = ""
            outputCopyTypst = ""
            isFractionOutput = false
            isPolarOutput = false
            isFactOutput = false
        } else if (state.hasResult && state.outputSlot.nodes.isNotEmpty()) {
            showingFinalResult = true
            showingPreview = false
            activeSlot = state.outputSlot
            outputCopyText = state.outputCopyText
            outputCopyLatex = state.outputCopyLatex
            outputCopyTypst = state.outputCopyTypst
            isFractionOutput = state.isFractionOutput
            isPolarOutput = state.indicators.polarOutput
            isFactOutput = state.indicators.factOutput
        } else {
            showingFinalResult = false
            showingPreview = false
            activeSlot = SlotNode.EMPTY
            outputCopyText = ""
            outputCopyLatex = ""
            outputCopyTypst = ""
            isFractionOutput = false
            isPolarOutput = false
            isFactOutput = false
        }
        contentDescription = when {
            showingFinalResult && outputCopyText.isNotEmpty() -> "Resultado: $outputCopyText"
            showingPreview -> "Vista previa del resultado"
            else -> "Sin resultado"
        }
        scrollXOffset = 0f
        recomputeLayout()
        invalidate()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        recomputeLayout()
    }

    private fun leftControlsWidth(): Float {
        return if (showingFinalResult && outputCopyText.isNotEmpty()) {
            if (isCmplxMode) dp(66f) else dp(62f)
        } else {
            dp(14f)
        }
    }

    fun getSdChipRectRelativeTo(relativeTo: View): RectF? {
        if (width <= 0 || height <= 0 || visibility != VISIBLE) return null
        val vLoc = IntArray(2)
        val rLoc = IntArray(2)
        getLocationInWindow(vLoc)
        relativeTo.getLocationInWindow(rLoc)
        val dx = (vLoc[0] - rLoc[0]).toFloat()
        val dy = (vLoc[1] - rLoc[1]).toFloat()
        val chipLeft = dp(12f)
        val chipW = if (isCmplxMode) dp(46f) else dp(42f)
        val chipH = if (isCmplxMode) dp(32f) else dp(23f)
        val chipTop = (height - chipH) * 0.5f
        return RectF(dx + chipLeft, dy + chipTop, dx + chipLeft + chipW, dy + chipTop + chipH)
    }

    private fun recomputeLayout() {
        if ((!showingFinalResult && !showingPreview) || activeSlot.nodes.isEmpty()) {
            layoutResult = null
            return
        }
        val availW = max(dp(80f), width - leftControlsWidth() - dp(16f))
        val availH = max(dp(28f), height - dp(8f))

        val textColor = if (showingPreview) Theme.TEXT_PREVIEW else Theme.TEXT_RESULT
        val muted = showingPreview
        var size = if (showingPreview) previewTextSizePx else baseTextSizePx
        var res = engine.layout(activeSlot, size, textColor, rightAlign = true, recordTargets = false, mutedPalette = muted)
        if (width > 0 && res.width > availW) {
            val ratio = (availW / res.width).coerceIn(0.66f, 1f)
            size = max(minTextSizePx, size * ratio)
            res = engine.layout(activeSlot, size, textColor, rightAlign = true, recordTargets = false, mutedPalette = muted)
        }
        if (height > 0 && res.height > availH) {
            val ratio = (availH / res.height).coerceIn(0.62f, 1f)
            size = max(minTextSizePx, size * ratio)
            res = engine.layout(activeSlot, size, textColor, rightAlign = true, recordTargets = false, mutedPalette = muted)
        }
        layoutResult = res
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return

        sdChipVisible = false
        if ((!showingFinalResult && !showingPreview) || activeSlot.nodes.isEmpty()) return

        if (showingFinalResult && rowPressed && !downInSd) {
            scratchRect.set(dp(4f), dp(2f), w - dp(4f), h - dp(2f))
            canvas.drawRoundRect(scratchRect, dp(10f), dp(10f), pressOverlayPaint)
        }

        val showControls = showingFinalResult && outputCopyText.isNotEmpty()
        var clipLeft = dp(12f)
        if (showControls) {
            val chipLeft = dp(12f)
            val chipW = if (isCmplxMode) dp(46f) else dp(42f)
            val chipH = if (isCmplxMode) dp(32f) else dp(23f)
            val chipTop = (h - chipH) * 0.5f
            sdChipRect.set(chipLeft, chipTop, chipLeft + chipW, chipTop + chipH)
            sdChipVisible = true

            if (isCmplxMode) {
                val shiftPreview = sdSwipedUp || sdDidShift || isShiftActive
                chipBgPaint.color = when {
                    shiftPreview -> Theme.SHIFT_BG
                    sdChipPressed -> Theme.withAlpha(Theme.CMPLX_CYAN, 0x55)
                    isPolarOutput -> Theme.CMPLX_BG
                    else -> Theme.PILL_IDLE_BG
                }
                chipStrokePaint.color = when {
                    shiftPreview -> Theme.SHIFT_GOLD
                    isPolarOutput -> Theme.CMPLX_BORDER
                    else -> Theme.PILL_IDLE_BORDER
                }
                val corner = dp(11f)
                canvas.drawRoundRect(sdChipRect, corner, corner, chipBgPaint)
                canvas.drawRoundRect(sdChipRect, corner, corner, chipStrokePaint)

                chipHintPaint.color = if (shiftPreview || isFractionOutput) Theme.SHIFT_GOLD else Theme.withAlpha(Theme.SHIFT_GOLD, 200)
                chipHintPaint.getFontMetrics(scratchFm)
                val hintY = sdChipRect.top + dp(9.5f) - (scratchFm.ascent + scratchFm.descent) * 0.5f
                canvas.drawText("S⇔D", sdChipRect.centerX(), hintY, chipHintPaint)

                chipTextPaint.color = when {
                    shiftPreview -> Theme.TEXT_MUTED
                    isPolarOutput -> Theme.CMPLX_CYAN
                    else -> Theme.TEXT_SECONDARY
                }
                chipTextPaint.getFontMetrics(scratchFm)
                val textY = sdChipRect.bottom - dp(8.5f) - (scratchFm.ascent + scratchFm.descent) * 0.5f
                canvas.drawText("r∠θ", sdChipRect.centerX(), textY, chipTextPaint)
            } else {
                val highlighted = isFractionOutput || isFactOutput
                chipBgPaint.color = when {
                    sdChipPressed -> Theme.withAlpha(Theme.ACCENT_PURPLE, 0x55)
                    highlighted -> Theme.ACCENT_PURPLE_SOFT
                    else -> Theme.PILL_IDLE_BG
                }
                chipStrokePaint.color = if (highlighted) Theme.ACCENT_PURPLE_BORDER else Theme.PILL_IDLE_BORDER
                canvas.drawRoundRect(sdChipRect, chipH * 0.5f, chipH * 0.5f, chipBgPaint)
                canvas.drawRoundRect(sdChipRect, chipH * 0.5f, chipH * 0.5f, chipStrokePaint)

                chipTextPaint.color = if (highlighted) Theme.ACCENT_PURPLE else Theme.TEXT_SECONDARY
                chipTextPaint.getFontMetrics(scratchFm)
                val textY = sdChipRect.centerY() - (scratchFm.ascent + scratchFm.descent) * 0.5f
                canvas.drawText("S⇔D", sdChipRect.centerX(), textY, chipTextPaint)
            }

            clipLeft = sdChipRect.right + dp(8f)
        }

        val res = layoutResult ?: return
        val rightEdge = w - dp(14f)
        val availW = max(1f, rightEdge - clipLeft)
        val maxScroll = max(0f, res.width - availW)
        scrollXOffset = scrollXOffset.coerceIn(0f, maxScroll)

        val drawX = if (res.width <= availW) {
            rightEdge - res.width
        } else {
            clipLeft - scrollXOffset
        }
        val drawY = (h - res.height) * 0.5f

        canvas.save()
        canvas.clipRect(clipLeft, 0f, w - dp(6f), h)
        engine.draw(canvas, res, drawX, drawY, activeSlotId = -1)
        canvas.restore()
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (!showingFinalResult || outputCopyText.isEmpty()) return false
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                downX = event.x
                downY = event.y
                downScrollX = scrollXOffset
                panning = false
                didLongPress = false
                sdSwipedUp = false
                sdDidShift = false
                removeCallbacks(longPressCopyRunnable)
                removeCallbacks(sdLongPressRunnable)
                downInSd = sdChipVisible &&
                    event.x >= sdChipRect.left - dp(6f) && event.x <= sdChipRect.right + dp(6f) &&
                    event.y >= sdChipRect.top - dp(8f) && event.y <= sdChipRect.bottom + dp(8f)
                sdChipPressed = downInSd
                rowPressed = !downInSd
                if (downInSd && isCmplxMode) {
                    postDelayed(sdLongPressRunnable, 360L)
                } else if (rowPressed && onLongPressCopy != null) {
                    postDelayed(longPressCopyRunnable, 420L)
                }
                invalidate()
                return true
            }

            MotionEvent.ACTION_MOVE -> {
                if (didLongPress || sdDidShift) return true
                val dx = event.x - downX
                if (downInSd && isCmplxMode) {
                    val dyUp = downY - event.y
                    if (!sdSwipedUp && dyUp >= dp(14f)) {
                        sdSwipedUp = true
                        removeCallbacks(sdLongPressRunnable)
                        Theme.performHaptic(this, HapticFeedbackConstants.CLOCK_TICK)
                        invalidate()
                    } else if (sdSwipedUp && dyUp < dp(6f)) {
                        sdSwipedUp = false
                        invalidate()
                    }
                    return true
                }
                if (!downInSd && abs(dx) > touchSlop) {
                    removeCallbacks(longPressCopyRunnable)
                    val res = layoutResult
                    val availW = max(1f, width - leftControlsWidth() - dp(16f))
                    if (res != null && res.width > availW) {
                        panning = true
                        rowPressed = false
                        scrollXOffset = (downScrollX - dx).coerceIn(0f, res.width - availW)
                        invalidate()
                    }
                }
                return true
            }

            MotionEvent.ACTION_UP -> {
                removeCallbacks(longPressCopyRunnable)
                removeCallbacks(sdLongPressRunnable)
                val wasSd = downInSd
                val wasSwipedSd = sdSwipedUp
                val wasDidShift = sdDidShift
                val wasPan = panning
                val wasLong = didLongPress
                sdChipPressed = false
                sdSwipedUp = false
                sdDidShift = false
                rowPressed = false
                downInSd = false
                panning = false
                didLongPress = false
                invalidate()
                if (!wasPan && !wasLong) {
                    if (wasSd) {
                        if (isCmplxMode) {
                            if ((wasSwipedSd || isShiftActive) && !wasDidShift) {
                                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                                onToggleSd?.invoke()
                            } else if (!wasDidShift) {
                                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                                onTogglePolar?.invoke()
                            }
                        } else {
                            Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                            onToggleSd?.invoke()
                        }
                    } else {
                        Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                        onCopyResult?.invoke(outputCopyText)
                    }
                }
                return true
            }

            MotionEvent.ACTION_CANCEL -> {
                removeCallbacks(longPressCopyRunnable)
                removeCallbacks(sdLongPressRunnable)
                sdChipPressed = false
                sdSwipedUp = false
                sdDidShift = false
                rowPressed = false
                downInSd = false
                panning = false
                didLongPress = false
                invalidate()
                return true
            }
        }
        return super.onTouchEvent(event)
    }
}

/**
 * Scrollable equation solutions panel inside the Display Card.
 * Displays status badge (`Raíces complejas`, `Raíz doble`, `Sin solución`, etc.),
 * global `S⇔D` toggle chip switching ALL roots between exact radicals/fractions and decimals,
 * crisp 2D `MiniMathView` rows with tap-to-copy, long-press format copy, and compact `→ Ans` chips.
 */
class EquationSolutionsView(context: Context) : LinearLayout(context) {

    var onCopyText: ((String) -> Unit)? = null
    var onLongPressCopy: ((plain: String, latex: String, typst: String) -> Unit)? = null
    var onUseAsAns: ((Int) -> Unit)? = null
    var onStoreSolutionToVar: ((index: Int, label: String) -> Unit)? = null
    var onToggleSd: (() -> Unit)? = null

    private val density = context.resources.displayMetrics.density
    private fun dp(v: Float): Float = v * density
    private fun dpInt(v: Float): Int = (v * density).toInt()

    private val headerRow: LinearLayout
    private val noteBadge: TextView
    private val sdChip: TextView
    private val rowsContainer: LinearLayout
    private val scrollView: ScrollView

    private var hasActiveContent: Boolean = false
    private var lastSolutions: List<SolutionItem> = emptyList()
    private var lastNote: String = ""
    private var lastSolutionStatus: String = "none"
    private var lastHasComplex: Boolean = false
    private var lastIsExact: Boolean = true
    private var lastPreferDecimals: Boolean = false
    private var lastAllowDenomRadicals: Boolean = false
    private var lastOutputLatex: String = ""
    private var lastOutputTypst: String = ""

    init {
        orientation = VERTICAL
        setPadding(dpInt(10f), dpInt(4f), dpInt(10f), dpInt(6f))

        headerRow = LinearLayout(context).apply {
            orientation = HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }

        noteBadge = TextView(context).apply {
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
            setPadding(dpInt(9f), dpInt(3.5f), dpInt(9f), dpInt(3.5f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(it, HapticFeedbackConstants.KEYBOARD_TAP)
                onToggleSd?.invoke()
            }
        }

        headerRow.addView(noteBadge, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        headerRow.addView(View(context), LayoutParams(0, 1, 1f))
        headerRow.addView(sdChip, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))

        addView(headerRow, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(5f)
        })

        rowsContainer = LinearLayout(context).apply {
            orientation = VERTICAL
        }

        scrollView = ScrollView(context).apply {
            isVerticalScrollBarEnabled = true
            overScrollMode = OVER_SCROLL_NEVER
            addView(rowsContainer, FrameLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }

        addView(scrollView, LayoutParams(LayoutParams.MATCH_PARENT, 0, 1f))
    }

    fun applyTheme() {
        if (!hasActiveContent) return
        renderContent(resetScroll = false)
    }

    fun updateState(state: EngineState) {
        if (!state.hasEquationOutput) {
            hasActiveContent = false
            lastSolutions = emptyList()
            lastNote = ""
            lastSolutionStatus = "none"
            lastHasComplex = false
            lastOutputLatex = ""
            lastOutputTypst = ""
            rowsContainer.removeAllViews()
            return
        }

        val showExact = state.isFractionOutput
        val changed = !hasActiveContent ||
            state.solutions != lastSolutions ||
            state.solutionNote != lastNote ||
            state.solutionStatus != lastSolutionStatus ||
            state.hasComplexSolutions != lastHasComplex ||
            showExact != lastIsExact ||
            state.indicators.preferDecimals != lastPreferDecimals ||
            state.indicators.allowDenomRadicals != lastAllowDenomRadicals ||
            state.outputCopyLatex != lastOutputLatex ||
            state.outputCopyTypst != lastOutputTypst
        if (!changed) return

        val solutionsChanged = state.solutions != lastSolutions || state.solutionNote != lastNote
        hasActiveContent = true
        lastSolutions = state.solutions
        lastNote = state.solutionNote
        lastSolutionStatus = state.solutionStatus
        lastHasComplex = state.hasComplexSolutions
        lastIsExact = showExact
        lastPreferDecimals = state.indicators.preferDecimals
        lastAllowDenomRadicals = state.indicators.allowDenomRadicals
        lastOutputLatex = state.outputCopyLatex
        lastOutputTypst = state.outputCopyTypst

        renderContent(resetScroll = solutionsChanged)
    }

    private fun renderContent(resetScroll: Boolean) {
        val solutions = lastSolutions
        val note = lastNote
        val showExact = lastIsExact
        val fullLatex = lastOutputLatex
        val fullTypst = lastOutputTypst

        val hasComplex = lastHasComplex
        val isNoSolution = lastSolutionStatus == "no_solution"

        if (note.isNotEmpty()) {
            noteBadge.text = note
            noteBadge.setPadding(dpInt(8f), dpInt(3f), dpInt(8f), dpInt(3f))
            when {
                hasComplex -> {
                    noteBadge.setTextColor(Theme.CMPLX_CYAN)
                    noteBadge.background = Theme.roundedDrawable(Theme.CMPLX_BG, dp(8f), dpInt(1f), Theme.CMPLX_BORDER)
                }
                isNoSolution -> {
                    noteBadge.setTextColor(Theme.ERROR_TEXT)
                    noteBadge.background = Theme.roundedDrawable(Theme.ERROR_BG, dp(8f), dpInt(1f), Theme.ERROR_BORDER)
                }
                else -> {
                    noteBadge.setTextColor(Theme.ACCENT_PURPLE)
                    noteBadge.background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(8f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
                }
            }
            noteBadge.visibility = VISIBLE
        } else if (solutions.isNotEmpty()) {
            noteBadge.text = if (solutions.size == 1) "Solución" else "Soluciones"
            noteBadge.setTextColor(Theme.TEXT_MUTED)
            noteBadge.background = null
            noteBadge.setPadding(dpInt(2f), dpInt(2f), dpInt(4f), dpInt(2f))
            noteBadge.visibility = VISIBLE
        } else {
            noteBadge.visibility = GONE
        }

        if (solutions.isNotEmpty()) {
            sdChip.visibility = VISIBLE
            sdChip.setTextColor(if (showExact) Theme.ACCENT_PURPLE else Theme.TEXT_SECONDARY)
            sdChip.background = Theme.roundedDrawable(
                fillColor = if (showExact) Theme.ACCENT_PURPLE_SOFT else Theme.PILL_IDLE_BG,
                radiusPx = dp(10f),
                strokeWidthPx = dpInt(1f),
                strokeColor = if (showExact) Theme.ACCENT_PURPLE_BORDER else Theme.PILL_IDLE_BORDER
            )
        } else {
            sdChip.visibility = GONE
        }

        rowsContainer.removeAllViews()
        if (solutions.isEmpty() && note.isNotEmpty()) {
            val statusCard = TextView(context).apply {
                text = note
                typeface = AppFonts.sansMedium
                setTextColor(if (isNoSolution) Theme.ERROR_TEXT else Theme.TEXT_PRIMARY)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
                gravity = Gravity.CENTER
                setPadding(dpInt(12f), dpInt(12f), dpInt(12f), dpInt(12f))
                background = Theme.roundedDrawable(
                    fillColor = if (isNoSolution) Theme.ERROR_BG else Theme.CARD_ELEVATED,
                    radiusPx = dp(11f),
                    strokeWidthPx = dpInt(1f),
                    strokeColor = if (isNoSolution) Theme.ERROR_BORDER else Theme.CARD_BORDER
                )
                if (note.isNotEmpty() || fullLatex.isNotEmpty() || fullTypst.isNotEmpty()) {
                    isClickable = true
                    isLongClickable = true
                    setOnLongClickListener {
                        Theme.performHaptic(it, HapticFeedbackConstants.LONG_PRESS)
                        onLongPressCopy?.invoke(note, fullLatex, fullTypst)
                        true
                    }
                }
            }
            rowsContainer.addView(statusCard, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        } else {
            for (idx in solutions.indices) {
                val sol = solutions[idx]
                rowsContainer.addView(
                    createSolutionRow(idx, sol, showExact, fullLatex, fullTypst),
                    LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                        if (idx < solutions.lastIndex) bottomMargin = dpInt(5f)
                    }
                )
            }
        }

        if (resetScroll) {
            scrollView.scrollTo(0, 0)
        }
    }

    private fun createSolutionRow(
        index: Int,
        sol: SolutionItem,
        showExact: Boolean,
        fullLatex: String,
        fullTypst: String
    ): View {
        val slotToShow = if (showExact && sol.exactSlot.nodes.isNotEmpty()) sol.exactSlot else sol.decimalSlot
        val copyText = sol.plain(showExact)
        val copyLatex = fullLatex
        val copyTypst = fullTypst

        val row = LinearLayout(context).apply {
            orientation = HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dpInt(8f), dpInt(6f), dpInt(8f), dpInt(6f))
            background = Theme.roundedDrawable(
                fillColor = Theme.CARD_ELEVATED,
                radiusPx = dp(11f),
                strokeWidthPx = dpInt(1f),
                strokeColor = if (sol.isComplex) Theme.CMPLX_BORDER else Theme.CARD_BORDER
            )
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(it, HapticFeedbackConstants.KEYBOARD_TAP)
                onCopyText?.invoke(copyText)
            }
            setOnLongClickListener {
                Theme.performHaptic(it, HapticFeedbackConstants.LONG_PRESS)
                onLongPressCopy?.invoke(copyText, copyLatex, copyTypst)
                true
            }
        }

        val labelPill = TextView(context).apply {
            text = sol.label
            typeface = AppFonts.monoBold
            setTextColor(if (sol.isComplex) Theme.CMPLX_CYAN else Theme.ACCENT_PURPLE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            gravity = Gravity.CENTER
            minWidth = dpInt(30f)
            setPadding(dpInt(7f), dpInt(3f), dpInt(7f), dpInt(3f))
            background = Theme.roundedDrawable(
                fillColor = if (sol.isComplex) Theme.CMPLX_BG else Theme.ACCENT_PURPLE_SOFT,
                radiusPx = dp(8f),
                strokeWidthPx = dpInt(1f),
                strokeColor = if (sol.isComplex) Theme.CMPLX_BORDER else Theme.ACCENT_PURPLE_BORDER
            )
        }

        val mathView = MiniMathView(
            context = context,
            textSizeSp = 17.5f,
            textColor = Theme.TEXT_RESULT,
            rightAlign = false
        ).apply {
            setSlot(slotToShow)
            isClickable = true
            setOnClickListener {
                Theme.performHaptic(it, HapticFeedbackConstants.KEYBOARD_TAP)
                onCopyText?.invoke(copyText)
            }
            setOnLongClickListener {
                Theme.performHaptic(it, HapticFeedbackConstants.LONG_PRESS)
                onLongPressCopy?.invoke(copyText, copyLatex, copyTypst)
                true
            }
        }

        val mathScroll = HorizontalScrollView(context).apply {
            isHorizontalScrollBarEnabled = false
            overScrollMode = OVER_SCROLL_NEVER
            isFillViewport = true
            addView(
                mathView,
                FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.WRAP_CONTENT,
                    FrameLayout.LayoutParams.WRAP_CONTENT,
                    Gravity.CENTER_VERTICAL
                )
            )
        }

        val ansChip = TextView(context).apply {
            text = "→ Ans"
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.ACCENT_PURPLE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f)
            setPadding(dpInt(8f), dpInt(4f), dpInt(8f), dpInt(4f))
            background = Theme.roundedDrawable(
                fillColor = Theme.ACCENT_PURPLE_SOFT,
                radiusPx = dp(8f),
                strokeWidthPx = dpInt(1f),
                strokeColor = Theme.ACCENT_PURPLE_BORDER
            )
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(it, HapticFeedbackConstants.KEYBOARD_TAP)
                onUseAsAns?.invoke(index)
            }
            setOnLongClickListener {
                Theme.performHaptic(it, HapticFeedbackConstants.LONG_PRESS)
                onStoreSolutionToVar?.invoke(index, sol.label)
                true
            }
        }

        row.addView(labelPill, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
            rightMargin = dpInt(9f)
        })
        row.addView(mathScroll, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dpInt(8f)
        })
        row.addView(ansChip, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        return row
    }
}

/**
 * Compact read-only 2D math view reused inside Equation Solutions, Linear Systems, and Visual History cards.
 * Shares a thread-local weak-cached `MathLayoutEngine` per (density, fontScale) to avoid per-card allocations.
 */
class MiniMathView(
    context: Context,
    private val textSizeSp: Float = 15f,
    textColor: Int = Theme.TEXT_PRIMARY,
    private val rightAlign: Boolean = false
) : View(context) {

    private enum class ColorRole { PRIMARY, RESULT, SECONDARY, CUSTOM }

    companion object {
        private val engineCache = object : ThreadLocal<HashMap<Long, WeakReference<MathLayoutEngine>>>() {
            override fun initialValue(): HashMap<Long, WeakReference<MathLayoutEngine>> = HashMap(2)
        }

        private fun sharedEngine(context: Context): MathLayoutEngine {
            val dm = context.resources.displayMetrics
            val minSpPx = Theme.sp(context, 10.5f)
            val key = (dm.density.toRawBits().toLong() shl 32) or
                (minSpPx.toRawBits().toLong() and 0xFFFFFFFFL)
            val map = engineCache.get()!!
            val existing = map[key]?.get()
            if (existing != null) return existing
            val created = MathLayoutEngine(context.applicationContext ?: context)
            map[key] = WeakReference(created)
            return created
        }
    }

    private val colorRole: ColorRole = when (textColor) {
        Theme.TEXT_RESULT -> ColorRole.RESULT
        Theme.TEXT_SECONDARY -> ColorRole.SECONDARY
        Theme.TEXT_PRIMARY -> ColorRole.PRIMARY
        else -> ColorRole.CUSTOM
    }

    private var currentTextColor: Int = textColor
    private var slot: SlotNode = SlotNode.EMPTY
    private var layoutResult: MathLayoutResult? = null
    private val baseTextSizePx = Theme.sp(context, textSizeSp)

    private fun getEngine(): MathLayoutEngine = sharedEngine(context)

    fun setSlot(newSlot: SlotNode) {
        slot = newSlot
        contentDescription = if (newSlot.nodes.isEmpty()) "Expresión vacía" else "Expresión matemática"
        layoutResult = getEngine().layout(slot, baseTextSizePx, currentTextColor, rightAlign = rightAlign, recordTargets = false)
        requestLayout()
        invalidate()
    }

    fun applyTheme(newTextColor: Int? = null) {
        currentTextColor = newTextColor ?: when (colorRole) {
            ColorRole.RESULT -> Theme.TEXT_RESULT
            ColorRole.SECONDARY -> Theme.TEXT_SECONDARY
            ColorRole.PRIMARY -> Theme.TEXT_PRIMARY
            ColorRole.CUSTOM -> currentTextColor
        }
        val eng = getEngine()
        eng.refreshTheme()
        layoutResult = eng.layout(slot, baseTextSizePx, currentTextColor, rightAlign = rightAlign, recordTargets = false)
        requestLayout()
        invalidate()
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val availW = MeasureSpec.getSize(widthMeasureSpec)
        val res = layoutResult ?: getEngine().layout(slot, baseTextSizePx, currentTextColor, rightAlign = rightAlign, recordTargets = false).also {
            layoutResult = it
        }
        val measuredW = when (MeasureSpec.getMode(widthMeasureSpec)) {
            MeasureSpec.EXACTLY -> availW
            MeasureSpec.AT_MOST -> min(availW, (res.width + paddingLeft + paddingRight + 4f).toInt())
            else -> (res.width + paddingLeft + paddingRight + 4f).toInt()
        }
        val minH = (baseTextSizePx * 1.32f).toInt()
        val desiredH = max(minH, (res.height + paddingTop + paddingBottom + 4f).toInt())
        val measuredH = resolveSize(desiredH, heightMeasureSpec)
        setMeasuredDimension(measuredW, measuredH)
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        val res = layoutResult ?: return
        val availW = max(1f, (width - paddingLeft - paddingRight).toFloat())
        val scale = if (res.width > availW) (availW / res.width).coerceAtLeast(0.62f) else 1f
        val drawW = res.width * scale
        val startX = if (rightAlign && drawW < availW) {
            width - paddingRight - drawW
        } else {
            paddingLeft.toFloat()
        }
        val startY = paddingTop + (height - paddingTop - paddingBottom - res.height * scale) * 0.5f

        canvas.save()
        canvas.clipRect(paddingLeft, 0, width - paddingRight, height)
        canvas.translate(startX, startY)
        if (scale < 1f) {
            canvas.scale(scale, scale)
        }
        getEngine().draw(canvas, res, 0f, 0f, activeSlotId = -1)
        canvas.restore()
    }
}
