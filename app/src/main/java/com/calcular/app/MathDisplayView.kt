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
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.animation.LinearInterpolator
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

/**
 * 120 Hz native Canvas 2D math expression display with:
 * - Exact 2D tap-to-place cursor (including entering edit mode from result/solutions view)
 * - Floating draggable purple teardrop handle with thumb offset & edge auto-scroll
 * - Smart direct scrub vs smooth viewport pan when expression overflows
 * - Animated blinking purple caret & overflow edge fades
 */
class MathDisplayView(context: Context) : View(context) {

    var onSetCursor: ((slotId: Int, offset: Int) -> Unit)? = null
    var onLongPressPaste: ((rawX: Float, rawY: Float) -> Unit)? = null

    private val engine = MathLayoutEngine(context)
    private val density = context.resources.displayMetrics.density
    private val touchSlop = ViewConfiguration.get(context).scaledTouchSlop.toFloat()

    private var baseTextSizePx = Theme.sp(context, 25f)
    private var minAutoTextSizePx = Theme.sp(context, 16f)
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
                    contentPadX = Theme.dp(context, 10f)
                    contentPadTop = Theme.dp(context, 4f)
                    contentPadBottom = Theme.dp(context, 16f)
                } else {
                    baseTextSizePx = Theme.sp(context, 25f)
                    minAutoTextSizePx = Theme.sp(context, 16f)
                    contentPadX = Theme.dp(context, 14f)
                    contentPadTop = Theme.dp(context, 8f)
                    contentPadBottom = Theme.dp(context, 22f)
                }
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

    private var scrollOffsetX = 0f
    private var scrollOffsetY = 0f

    // Cursor blinking state
    private var caretAlpha = 1f
    private val blinkAnimator = ValueAnimator.ofFloat(1f, 1f, 0.12f, 0.12f, 1f).apply {
        duration = 1050L
        repeatCount = ValueAnimator.INFINITE
        interpolator = LinearInterpolator()
        addUpdateListener { anim ->
            caretAlpha = anim.animatedValue as Float
            if (cursor.visible && !isError) {
                invalidate()
            }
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
            performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            onLongPressPaste?.invoke(downRawX, downRawY)
        }
    }

    // Edge auto-scroll during handle drag
    private var autoScrollVelocityX = 0f
    private val autoScrollRunnable = object : Runnable {
        override fun run() {
            if (dragMode == DragMode.HANDLE_DRAG && abs(autoScrollVelocityX) > 0.1f) {
                scrollOffsetX = clampScrollX(scrollOffsetX + autoScrollVelocityX)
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

    private fun dp(v: Float): Float = v * density

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        if (!blinkAnimator.isStarted) {
            blinkAnimator.start()
        }
    }

    override fun onDetachedFromWindow() {
        removeCallbacks(autoScrollRunnable)
        removeCallbacks(longPressPasteRunnable)
        blinkAnimator.cancel()
        super.onDetachedFromWindow()
    }

    fun updateState(state: EngineState) {
        val cursorChanged = state.cursor != cursor
        currentSlot = state.inputSlot
        cursor = state.cursor
        isError = state.isError
        errorMessage = state.errorMessage

        recomputeLayout(ensureCursorVisible = cursorChanged || dragMode == DragMode.NONE)
        if (cursorChanged) {
            resetBlinkSolid()
        }
        invalidate()
    }

    fun updateSlot(slot: SlotNode, cursorState: CursorState) {
        val cursorChanged = cursorState != cursor
        currentSlot = slot
        cursor = cursorState
        isError = false
        errorMessage = ""

        recomputeLayout(ensureCursorVisible = cursorChanged || dragMode == DragMode.NONE)
        if (cursorChanged) {
            resetBlinkSolid()
        }
        invalidate()
    }

    private fun resetBlinkSolid() {
        caretAlpha = 1f
        if (isAttachedToWindow) {
            blinkAnimator.cancel()
            blinkAnimator.start()
        }
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (w > 0) {
            leftFadeShader = LinearGradient(
                0f, 0f, fadeWidth, 0f,
                Theme.DISPLAY_CARD, Color.TRANSPARENT, Shader.TileMode.CLAMP
            )
            rightFadeShader = LinearGradient(
                w - fadeWidth, 0f, w.toFloat(), 0f,
                Color.TRANSPARENT, Theme.DISPLAY_CARD, Shader.TileMode.CLAMP
            )
        }
        recomputeLayout(ensureCursorVisible = true)
    }

    private fun recomputeLayout(ensureCursorVisible: Boolean) {
        val availH = max(dp(34f), height - contentPadTop - contentPadBottom)
        var chosenSize = baseTextSizePx
        var res = engine.layout(currentSlot, chosenSize, Theme.TEXT_PRIMARY, rightAlign = false, recordTargets = true)

        if (height > 0 && res.height > availH) {
            val ratio = (availH / res.height).coerceIn(0.64f, 1f)
            chosenSize = max(minAutoTextSizePx, baseTextSizePx * ratio)
            res = engine.layout(currentSlot, chosenSize, Theme.TEXT_PRIMARY, rightAlign = false, recordTargets = true)
        }

        layoutResult = res
        layoutOriginX = contentPadX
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
            statusTitlePaint.color = Theme.ERROR_TEXT
            statusTitlePaint.textSize = Theme.sp(context, 18.5f)
            statusSubPaint.color = Theme.ERROR_SUB
            statusSubPaint.alpha = 225
            statusSubPaint.textSize = Theme.sp(context, 12.5f)
            val msg = errorMessage.ifEmpty { "Error de cálculo" }
            canvas.drawText(msg, w * 0.5f, h * 0.46f, statusTitlePaint)
            canvas.drawText("Toca aquí para corregir · AC borra", w * 0.5f, h * 0.46f + dp(23f), statusSubPaint)
            return
        }

        if (currentSlot.nodes.isEmpty() && !cursor.visible && placeholderText.isNotEmpty()) {
            placeholderPaint.textSize = Theme.sp(context, if (compactMode) 14f else 17f)
            val fm = placeholderPaint.fontMetrics
            val py = h * 0.5f - (fm.ascent + fm.descent) * 0.5f
            canvas.drawText(placeholderText, contentPadX, py, placeholderPaint)
            return
        }

        val res = layoutResult ?: return
        val drawX = layoutOriginX - scrollOffsetX
        val drawY = layoutOriginY - scrollOffsetY
        val activeSlotId = if (cursor.visible) cursor.slotId else -1

        canvas.save()
        canvas.clipRect(0f, 0f, w, h)
        engine.draw(canvas, res, drawX, drawY, activeSlotId = activeSlotId)

        if (cursor.visible) {
            val caret = res.findCaret(cursor.slotId, cursor.offset)
            if (caret != null) {
                val cx = drawX + caret.x
                val topY = drawY + caret.topY
                val botY = drawY + caret.bottomY
                val barW = dp(2.3f)
                val effectiveAlpha = if (dragMode == DragMode.HANDLE_DRAG || dragMode == DragMode.DIRECT_SCRUB) {
                    255
                } else {
                    (caretAlpha * 255f).toInt().coerceIn(25, 255)
                }

                caretPaint.alpha = effectiveAlpha
                caretRect.set(cx - barW * 0.5f, topY, cx + barW * 0.5f, botY)
                canvas.drawRoundRect(caretRect, barW * 0.5f, barW * 0.5f, caretPaint)

                drawTeardropHandle(canvas, cx, botY + dp(2f), dragging = dragMode == DragMode.HANDLE_DRAG)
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

    private fun drawTeardropHandle(canvas: Canvas, tipX: Float, tipY: Float, dragging: Boolean) {
        val scale = if (dragging) 1.22f else 1.0f
        val r = dp(if (compactMode) 6.0f else 7.0f) * scale
        val clampedTipY = min(tipY, height - r * 2.15f - dp(2f))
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

        handleFillPaint.color = if (dragging) 0xFFC7A4FF.toInt() else Theme.ACCENT_PURPLE
        canvas.drawPath(teardropPath, handleFillPaint)
        canvas.drawPath(teardropPath, handleHaloPaint)
        canvas.drawCircle(tipX, centerY + r * 0.08f, r * 0.28f, handleDotPaint)
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (isError) {
            if (event.actionMasked == MotionEvent.ACTION_DOWN) return true
            if (event.actionMasked == MotionEvent.ACTION_UP) {
                performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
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
                    performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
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
                        performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                        onSetCursor?.invoke(hit.slotId, hit.offset)
                    } else if (compactMode && currentSlot.slotId >= 0) {
                        performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                        onSetCursor?.invoke(currentSlot.slotId, currentSlot.nodes.size)
                    }
                }
                dragMode = DragMode.NONE
                didLongPress = false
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
            performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
            onSetCursor?.invoke(hit.slotId, hit.offset)
        }
    }

    private fun updateEdgeAutoScroll(screenX: Float) {
        val edgeZone = dp(30f)
        val maxSpeed = dp(7.5f)
        val newVel = when {
            screenX < edgeZone && scrollOffsetX > 0f -> -maxSpeed * ((edgeZone - screenX) / edgeZone)
            screenX > width - edgeZone && scrollOffsetX < maxScrollX() -> maxSpeed * ((screenX - (width - edgeZone)) / edgeZone)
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
 *    in sleek muted `#8D84AD`.
 */
class MathResultView(context: Context) : View(context) {

    var onCopyResult: ((String) -> Unit)? = null
    var onLongPressCopy: ((plain: String, latex: String, typst: String) -> Unit)? = null
    var onToggleSd: (() -> Unit)? = null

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

    private var layoutResult: MathLayoutResult? = null
    private var scrollXOffset = 0f

    private val sdChipRect = RectF()
    private var sdChipVisible = false
    private var sdChipPressed = false
    private var rowPressed = false

    private var downX = 0f
    private var downY = 0f
    private var downScrollX = 0f
    private var panning = false
    private var downInSd = false
    private var didLongPress = false

    private val longPressCopyRunnable = Runnable {
        if (rowPressed && !downInSd && !panning && showingFinalResult && outputCopyText.isNotEmpty() && onLongPressCopy != null) {
            didLongPress = true
            rowPressed = false
            performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            invalidate()
            onLongPressCopy?.invoke(
                outputCopyText,
                outputCopyLatex.ifEmpty { outputCopyText },
                outputCopyTypst.ifEmpty { outputCopyText }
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
    private val copyIconPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(1.4f)
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
        color = Theme.TEXT_MUTED
    }
    private val pressOverlayPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
        color = 0x18B48AFF
    }
    private val scratchRect = RectF()
    private val scratchPath = Path()

    private fun dp(v: Float): Float = v * density

    override fun onDetachedFromWindow() {
        removeCallbacks(longPressCopyRunnable)
        super.onDetachedFromWindow()
    }

    fun updateState(state: EngineState) {
        if (state.isError || state.hasEquationOutput) {
            showingFinalResult = false
            showingPreview = false
            activeSlot = SlotNode.EMPTY
            outputCopyText = ""
            outputCopyLatex = ""
            outputCopyTypst = ""
            isFractionOutput = false
        } else if (state.cursor.visible && state.hasPreview && state.previewSlot.nodes.isNotEmpty()) {
            showingFinalResult = false
            showingPreview = true
            activeSlot = state.previewSlot
            outputCopyText = ""
            outputCopyLatex = ""
            outputCopyTypst = ""
            isFractionOutput = false
        } else if (state.hasResult && state.outputSlot.nodes.isNotEmpty()) {
            showingFinalResult = true
            showingPreview = false
            activeSlot = state.outputSlot
            outputCopyText = state.outputCopyText
            outputCopyLatex = state.outputCopyLatex.ifEmpty { state.outputCopyText }
            outputCopyTypst = state.outputCopyTypst.ifEmpty { state.outputCopyText }
            isFractionOutput = state.isFractionOutput
        } else {
            showingFinalResult = false
            showingPreview = false
            activeSlot = SlotNode.EMPTY
            outputCopyText = ""
            outputCopyLatex = ""
            outputCopyTypst = ""
            isFractionOutput = false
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
            dp(80f)
        } else {
            dp(14f)
        }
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
            val iconCx = dp(20f)
            val iconCy = h * 0.5f
            drawCopyIcon(canvas, iconCx, iconCy, dp(6.2f))

            val chipLeft = dp(33f)
            val chipW = dp(40f)
            val chipH = dp(23f)
            val chipTop = (h - chipH) * 0.5f
            sdChipRect.set(chipLeft, chipTop, chipLeft + chipW, chipTop + chipH)
            sdChipVisible = true

            chipBgPaint.color = when {
                sdChipPressed -> 0x55B48AFF
                isFractionOutput -> Theme.ACCENT_PURPLE_SOFT
                else -> Theme.PILL_IDLE_BG
            }
            chipStrokePaint.color = if (isFractionOutput) Theme.ACCENT_PURPLE_BORDER else Theme.PILL_IDLE_BORDER
            canvas.drawRoundRect(sdChipRect, chipH * 0.5f, chipH * 0.5f, chipBgPaint)
            canvas.drawRoundRect(sdChipRect, chipH * 0.5f, chipH * 0.5f, chipStrokePaint)

            chipTextPaint.color = if (isFractionOutput) Theme.ACCENT_PURPLE else Theme.TEXT_SECONDARY
            val fm = chipTextPaint.fontMetrics
            val textY = sdChipRect.centerY() - (fm.ascent + fm.descent) * 0.5f
            canvas.drawText("S⇔D", sdChipRect.centerX(), textY, chipTextPaint)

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

    private fun drawCopyIcon(canvas: Canvas, cx: Float, cy: Float, r: Float) {
        val cr = dp(1.6f)
        scratchRect.set(cx - r * 0.25f, cy - r * 0.25f, cx + r * 0.9f, cy + r * 0.9f)
        canvas.drawRoundRect(scratchRect, cr, cr, copyIconPaint)
        scratchPath.reset()
        scratchPath.moveTo(cx - r * 0.42f, cy + r * 0.45f)
        scratchPath.lineTo(cx - r * 0.85f, cy + r * 0.45f)
        scratchPath.lineTo(cx - r * 0.85f, cy - r * 0.85f)
        scratchPath.lineTo(cx + r * 0.45f, cy - r * 0.85f)
        scratchPath.lineTo(cx + r * 0.45f, cy - r * 0.42f)
        canvas.drawPath(scratchPath, copyIconPaint)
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
                removeCallbacks(longPressCopyRunnable)
                downInSd = sdChipVisible &&
                    event.x >= sdChipRect.left - dp(6f) && event.x <= sdChipRect.right + dp(6f) &&
                    event.y >= sdChipRect.top - dp(8f) && event.y <= sdChipRect.bottom + dp(8f)
                sdChipPressed = downInSd
                rowPressed = !downInSd
                if (rowPressed && onLongPressCopy != null) {
                    postDelayed(longPressCopyRunnable, 420L)
                }
                invalidate()
                return true
            }

            MotionEvent.ACTION_MOVE -> {
                if (didLongPress) return true
                val dx = event.x - downX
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
                val wasSd = downInSd
                val wasPan = panning
                val wasLong = didLongPress
                sdChipPressed = false
                rowPressed = false
                downInSd = false
                panning = false
                didLongPress = false
                invalidate()
                if (!wasPan && !wasLong) {
                    performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    if (wasSd) {
                        onToggleSd?.invoke()
                    } else {
                        onCopyResult?.invoke(outputCopyText)
                    }
                }
                return true
            }

            MotionEvent.ACTION_CANCEL -> {
                removeCallbacks(longPressCopyRunnable)
                sdChipPressed = false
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
    var onToggleSd: (() -> Unit)? = null

    private val density = context.resources.displayMetrics.density
    private fun dp(v: Float): Float = v * density
    private fun dpInt(v: Float): Int = (v * density).toInt()

    private val headerRow: LinearLayout
    private val noteBadge: TextView
    private val sdChip: TextView
    private val rowsContainer: LinearLayout
    private val scrollView: ScrollView

    private var lastSolutions: List<SolutionItem> = emptyList()
    private var lastNote: String = ""
    private var lastIsExact: Boolean = true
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
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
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

    fun updateState(state: EngineState) {
        if (!state.hasEquationOutput) {
            lastSolutions = emptyList()
            lastNote = ""
            lastOutputLatex = ""
            lastOutputTypst = ""
            rowsContainer.removeAllViews()
            return
        }

        val showExact = state.isFractionOutput
        val changed = state.solutions != lastSolutions ||
            state.solutionNote != lastNote ||
            showExact != lastIsExact ||
            state.outputCopyLatex != lastOutputLatex ||
            state.outputCopyTypst != lastOutputTypst
        if (!changed) return

        val solutionsChanged = state.solutions != lastSolutions || state.solutionNote != lastNote
        lastSolutions = state.solutions
        lastNote = state.solutionNote
        lastIsExact = showExact
        lastOutputLatex = state.outputCopyLatex
        lastOutputTypst = state.outputCopyTypst

        val hasComplex = state.solutions.any { it.isComplex } ||
            state.solutionNote.contains("complej", ignoreCase = true)
        val isNoSolution = state.solutionNote.contains("Sin solución", ignoreCase = true)

        if (state.solutionNote.isNotEmpty()) {
            noteBadge.text = state.solutionNote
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
        } else if (state.solutions.isNotEmpty()) {
            noteBadge.text = if (state.solutions.size == 1) "Solución" else "Soluciones"
            noteBadge.setTextColor(Theme.TEXT_MUTED)
            noteBadge.background = null
            noteBadge.setPadding(dpInt(2f), dpInt(2f), dpInt(4f), dpInt(2f))
            noteBadge.visibility = VISIBLE
        } else {
            noteBadge.visibility = GONE
        }

        if (state.solutions.isNotEmpty()) {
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
        if (state.solutions.isEmpty() && state.solutionNote.isNotEmpty()) {
            val statusCard = TextView(context).apply {
                text = state.solutionNote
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
                if (state.outputCopyLatex.isNotEmpty() || state.outputCopyTypst.isNotEmpty()) {
                    isClickable = true
                    isLongClickable = true
                    setOnLongClickListener {
                        performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                        onLongPressCopy?.invoke(
                            state.solutionNote,
                            state.outputCopyLatex,
                            state.outputCopyTypst
                        )
                        true
                    }
                }
            }
            rowsContainer.addView(statusCard, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        } else {
            for (idx in state.solutions.indices) {
                val sol = state.solutions[idx]
                rowsContainer.addView(
                    createSolutionRow(idx, sol, showExact, state.outputCopyLatex, state.outputCopyTypst),
                    LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
                        if (idx < state.solutions.lastIndex) bottomMargin = dpInt(5f)
                    }
                )
            }
        }

        if (solutionsChanged) {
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
        val copyLatex = fullLatex.ifEmpty { sol.latex(showExact) }
        val copyTypst = fullTypst.ifEmpty { sol.typst(showExact) }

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
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                onCopyText?.invoke(copyText)
            }
            setOnLongClickListener {
                performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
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
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                onCopyText?.invoke(copyText)
            }
            setOnLongClickListener {
                performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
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
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                onUseAsAns?.invoke(index)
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
 */
class MiniMathView(
    context: Context,
    private val textSizeSp: Float = 15f,
    private val textColor: Int = Theme.TEXT_PRIMARY,
    private val rightAlign: Boolean = false
) : View(context) {

    private val engine = MathLayoutEngine(context)
    private var slot: SlotNode = SlotNode.EMPTY
    private var layoutResult: MathLayoutResult? = null
    private val baseTextSizePx = Theme.sp(context, textSizeSp)

    fun setSlot(newSlot: SlotNode) {
        slot = newSlot
        layoutResult = engine.layout(slot, baseTextSizePx, textColor, rightAlign = rightAlign, recordTargets = false)
        requestLayout()
        invalidate()
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val availW = MeasureSpec.getSize(widthMeasureSpec)
        val res = layoutResult ?: engine.layout(slot, baseTextSizePx, textColor, rightAlign = rightAlign, recordTargets = false).also {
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
        engine.draw(canvas, res, 0f, 0f, activeSlotId = -1)
        canvas.restore()
    }
}
