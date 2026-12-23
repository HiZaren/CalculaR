package com.calcular.app

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.animation.DecelerateInterpolator
import android.view.animation.LinearInterpolator
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import kotlin.math.min

/**
 * Interactive 5-step spotlight onboarding tutorial overlay:
 * - Hardware-accelerated translucent scrim using `Path.FillType.EVEN_ODD` rounded cutout
 * - Pulsing luminous accent highlight ring
 * - Live upward-swipe gesture cue & pass-through touch on Step 0 so the user tries swiping up on `√□`
 * - Floating Spanish tooltip card positioned automatically above or below the spotlight target
 */
class TutorialOverlayView(context: Context) : FrameLayout(context) {

    data class StepTarget(
        val title: String,
        val body: String,
        val cornerRadiusDp: Float = 14f,
        val padDp: Float = 5f,
        val rectProvider: () -> RectF?
    )

    var onFinished: ((skipped: Boolean) -> Unit)? = null

    var isOpen: Boolean = false
        private set

    private val density = context.resources.displayMetrics.density
    private fun dp(v: Float): Float = v * density
    private fun dpInt(v: Float): Int = (v * density).toInt()

    private val scrimView: SpotlightScrimView
    private val card: LinearLayout
    private val stepCounterText: TextView
    private val skipBtn: TextView
    private val titleText: TextView
    private val bodyText: TextView
    private val successPill: TextView
    private val dotsRow: LinearLayout
    private val dotViews = ArrayList<View>(5)
    private val prevBtn: TextView
    private val nextBtn: TextView

    private var steps: List<StepTarget> = emptyList()
    private var currentStep = 0
    private var step0Completed = false
    private var topInsetPx = 0
    private var bottomInsetPx = 0

    private val autoAdvanceRunnable = Runnable {
        if (isOpen && currentStep == 0 && step0Completed) {
            goToStep(1)
        }
    }

    init {
        visibility = GONE
        isClickable = false
        isFocusable = true

        scrimView = SpotlightScrimView(context) { stepIdx ->
            stepIdx == 0
        }
        addView(scrimView, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))

        card = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            elevation = dp(14f)
            isClickable = true
            isFocusable = true
            setPadding(dpInt(16f), dpInt(14f), dpInt(16f), dpInt(14f))
            background = Theme.roundedDrawable(Theme.SHEET_BG, dp(18f), dpInt(1.3f), Theme.ACCENT_PURPLE_BORDER)
        }

        // Header: Paso X de 5  ...  Saltar
        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        stepCounterText = TextView(context).apply {
            typeface = AppFonts.sansBold
            setTextColor(Theme.ACCENT_PURPLE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
        }
        skipBtn = TextView(context).apply {
            text = "Saltar"
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.TEXT_MUTED)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            setPadding(dpInt(8f), dpInt(3f), dpInt(4f), dpInt(3f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(it, HapticFeedbackConstants.KEYBOARD_TAP)
                finish(skipped = true)
            }
        }
        header.addView(stepCounterText, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        header.addView(skipBtn, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        card.addView(header, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(6f)
        })

        titleText = TextView(context).apply {
            typeface = AppFonts.sansBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 16.5f)
        }
        card.addView(titleText, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(5f)
        })

        bodyText = TextView(context).apply {
            typeface = AppFonts.sansRegular
            setTextColor(Theme.TEXT_SECONDARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            setLineSpacing(dp(2f), 1f)
        }
        card.addView(bodyText, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(10f)
        })

        successPill = TextView(context).apply {
            text = "¡Perfecto! Así se activan las funciones doradas"
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.SHIFT_GOLD)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.8f)
            gravity = Gravity.CENTER
            setPadding(dpInt(10f), dpInt(6f), dpInt(10f), dpInt(6f))
            background = Theme.roundedDrawable(Theme.SHIFT_BG, dp(10f), dpInt(1f), Theme.SHIFT_BORDER)
            visibility = GONE
        }
        card.addView(successPill, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = dpInt(10f)
        })

        // Footer: progress dots + Anterior + Siguiente / ¡Empezar!
        val footer = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }

        dotsRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        for (i in 0 until 5) {
            val dot = View(context)
            dotViews.add(dot)
            dotsRow.addView(
                dot,
                LinearLayout.LayoutParams(dpInt(7f), dpInt(7f)).apply {
                    if (i < 4) rightMargin = dpInt(5f)
                }
            )
        }

        prevBtn = TextView(context).apply {
            text = "Anterior"
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.TEXT_SECONDARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            setPadding(dpInt(11f), dpInt(7f), dpInt(11f), dpInt(7f))
            background = Theme.roundedDrawable(Theme.PILL_IDLE_BG, dp(10f), dpInt(1f), Theme.PILL_IDLE_BORDER)
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(it, HapticFeedbackConstants.KEYBOARD_TAP)
                if (currentStep > 0) goToStep(currentStep - 1)
            }
        }

        nextBtn = TextView(context).apply {
            text = "Siguiente"
            typeface = AppFonts.sansBold
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            setPadding(dpInt(14f), dpInt(7f), dpInt(14f), dpInt(7f))
            background = Theme.gradientRoundedDrawable(Theme.EQUALS_START, Theme.EQUALS_END, dp(10f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(it, HapticFeedbackConstants.KEYBOARD_TAP)
                if (currentStep < steps.lastIndex) {
                    goToStep(currentStep + 1)
                } else {
                    finish(skipped = false)
                }
            }
        }

        footer.addView(dotsRow, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        footer.addView(prevBtn, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
            rightMargin = dpInt(7f)
        })
        footer.addView(nextBtn, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        card.addView(footer)

        addView(
            card,
            LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT, Gravity.TOP).apply {
                leftMargin = dpInt(16f)
                rightMargin = dpInt(16f)
            }
        )
    }

    fun applyTheme() {
        card.background = Theme.roundedDrawable(Theme.SHEET_BG, dp(18f), dpInt(1.3f), Theme.ACCENT_PURPLE_BORDER)
        stepCounterText.setTextColor(Theme.ACCENT_PURPLE)
        skipBtn.setTextColor(Theme.TEXT_MUTED)
        titleText.setTextColor(Theme.TEXT_PRIMARY)
        bodyText.setTextColor(Theme.TEXT_SECONDARY)
        successPill.setTextColor(Theme.SHIFT_GOLD)
        successPill.background = Theme.roundedDrawable(Theme.SHIFT_BG, dp(10f), dpInt(1f), Theme.SHIFT_BORDER)
        prevBtn.setTextColor(Theme.TEXT_SECONDARY)
        prevBtn.background = Theme.roundedDrawable(Theme.PILL_IDLE_BG, dp(10f), dpInt(1f), Theme.PILL_IDLE_BORDER)
        nextBtn.setTextColor(Color.WHITE)
        nextBtn.background = Theme.gradientRoundedDrawable(Theme.EQUALS_START, Theme.EQUALS_END, dp(10f))
        updateDotsTheme()
        scrimView.applyTheme()
    }

    private fun updateDotsTheme() {
        for (i in dotViews.indices) {
            val active = i == currentStep
            val lp = dotViews[i].layoutParams as LinearLayout.LayoutParams
            lp.width = dpInt(if (active) 18f else 7f)
            lp.height = dpInt(7f)
            dotViews[i].layoutParams = lp
            dotViews[i].background = Theme.roundedDrawable(
                fillColor = if (active) Theme.ACCENT_PURPLE else Theme.PILL_IDLE_BORDER,
                radiusPx = dp(4f)
            )
        }
    }

    fun applyInsets(topPx: Int, bottomPx: Int) {
        topInsetPx = topPx
        bottomInsetPx = bottomPx
        if (isOpen) {
            updateSpotlightAndCard(animateCutout = false)
        }
    }

    fun isOnSwipeStep(): Boolean = isOpen && currentStep == 0

    fun setSteps(stepList: List<StepTarget>) {
        steps = stepList
    }

    fun start() {
        if (steps.isEmpty()) return
        removeCallbacks(autoAdvanceRunnable)
        currentStep = 0
        step0Completed = false
        isOpen = true
        applyTheme()
        visibility = VISIBLE
        alpha = 0f
        animate().alpha(1f).setDuration(200L).setInterpolator(DecelerateInterpolator()).start()
        scrimView.startAnimations()
        post { goToStep(0, animateCutout = false) }
    }

    fun notifyStep1GestureCompleted() {
        if (!isOpen || currentStep != 0 || step0Completed) return
        step0Completed = true
        successPill.visibility = VISIBLE
        scrimView.setSwipeCueVisible(false)
        post { positionCardForCurrentSpotlight() }
        removeCallbacks(autoAdvanceRunnable)
        postDelayed(autoAdvanceRunnable, 950L)
    }

    fun finish(skipped: Boolean) {
        if (!isOpen) return
        removeCallbacks(autoAdvanceRunnable)
        isOpen = false
        scrimView.stopAnimations()
        animate().alpha(0f).setDuration(160L).withEndAction {
            if (!isOpen) visibility = GONE
        }.start()
        onFinished?.invoke(skipped)
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        super.onLayout(changed, left, top, right, bottom)
        if (isOpen && changed) {
            post { updateSpotlightAndCard(animateCutout = false) }
        }
    }

    private fun goToStep(index: Int, animateCutout: Boolean = true) {
        if (steps.isEmpty()) return
        removeCallbacks(autoAdvanceRunnable)
        currentStep = index.coerceIn(0, steps.lastIndex)
        val step = steps[currentStep]

        stepCounterText.text = "Paso ${currentStep + 1} de ${steps.size}"
        titleText.text = step.title
        bodyText.text = step.body

        successPill.visibility = if (currentStep == 0 && step0Completed) VISIBLE else GONE
        prevBtn.visibility = if (currentStep == 0) GONE else VISIBLE
        nextBtn.text = if (currentStep == steps.lastIndex) "¡Empezar!" else "Siguiente"

        updateDotsTheme()

        scrimView.currentStepIndex = currentStep
        scrimView.setSwipeCueVisible(currentStep == 0 && !step0Completed)
        updateSpotlightAndCard(animateCutout = animateCutout)
    }

    private fun updateSpotlightAndCard(animateCutout: Boolean) {
        val step = steps.getOrNull(currentStep) ?: return
        val rawRect = step.rectProvider()
        val rect = if (rawRect != null) {
            val pad = dp(step.padDp)
            RectF(rawRect.left - pad, rawRect.top - pad, rawRect.right + pad, rawRect.bottom + pad)
        } else {
            RectF(width * 0.25f, height * 0.4f, width * 0.75f, height * 0.55f)
        }

        scrimView.setSpotlight(rect, dp(step.cornerRadiusDp), animateCutout)
        positionCardForSpotlight(rect)
    }

    private fun positionCardForCurrentSpotlight() {
        val rect = scrimView.getTargetRect()
        positionCardForSpotlight(rect)
    }

    private fun positionCardForSpotlight(spot: RectF) {
        if (width <= 0 || height <= 0) return
        val wSpec = MeasureSpec.makeMeasureSpec((width - dpInt(32f)).coerceAtLeast(100), MeasureSpec.EXACTLY)
        val hSpec = MeasureSpec.makeMeasureSpec(height, MeasureSpec.AT_MOST)
        card.measure(wSpec, hSpec)
        val cardH = card.measuredHeight.toFloat()

        val gap = dp(16f)
        val minY = topInsetPx + dp(12f)
        val maxY = (height - bottomInsetPx - cardH - dp(12f)).coerceAtLeast(minY)

        val desiredY = if (spot.centerY() > height * 0.48f) {
            spot.top - gap - cardH
        } else {
            spot.bottom + gap
        }

        val finalY = desiredY.coerceIn(minY, maxY)
        card.animate().cancel()
        card.animate()
            .y(finalY)
            .setDuration(200L)
            .setInterpolator(DecelerateInterpolator())
            .start()
    }

    /**
     * Helper to compute a view's bounding RectF in the coordinate space of [relativeTo].
     */
    companion object {
        fun rectOf(view: View, relativeTo: View): RectF? {
            if (view.width <= 0 || view.height <= 0 || view.visibility != VISIBLE) return null
            val vLoc = IntArray(2)
            val rLoc = IntArray(2)
            view.getLocationInWindow(vLoc)
            relativeTo.getLocationInWindow(rLoc)
            val l = (vLoc[0] - rLoc[0]).toFloat()
            val t = (vLoc[1] - rLoc[1]).toFloat()
            return RectF(l, t, l + view.width, t + view.height)
        }

        fun unionOf(views: List<View>, relativeTo: View): RectF? {
            var acc: RectF? = null
            for (v in views) {
                val r = rectOf(v, relativeTo) ?: continue
                if (acc == null) {
                    acc = RectF(r)
                } else {
                    acc.union(r)
                }
            }
            return acc
        }
    }

    private class SpotlightScrimView(
        context: Context,
        private val allowPassThrough: (stepIdx: Int) -> Boolean
    ) : View(context) {

        var currentStepIndex = 0
        private var showSwipeCue = false
        private var animationsRequested = false

        private val density = context.resources.displayMetrics.density
        private fun dp(v: Float): Float = v * density

        private val targetRect = RectF()
        private val drawRect = RectF()
        private var startRect = RectF()
        private val glowRect = RectF()
        private var cornerRadius = dp(14f)
        private var rectAnimator: ValueAnimator? = null

        private var pulseT = 0f
        private var pulseAnimator: ValueAnimator? = null

        private var swipeT = 0f
        private var swipeAnimator: ValueAnimator? = null

        private val scrimPath = Path().apply {
            fillType = Path.FillType.EVEN_ODD
        }
        private val scrimPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = if (Theme.IS_LIGHT) 0xA8120D24.toInt() else 0xCC07050E.toInt()
            style = Paint.Style.FILL
        }
        private val ringPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = Theme.ACCENT_PURPLE
        }
        private val cueDotPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = Theme.SHIFT_GOLD
        }
        private val cueTrailPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeCap = Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
            color = Theme.SHIFT_GOLD
        }
        private val arrowPath = Path()

        fun applyTheme() {
            scrimPaint.color = if (Theme.IS_LIGHT) 0xA8120D24.toInt() else 0xCC07050E.toInt()
            ringPaint.color = Theme.ACCENT_PURPLE
            cueDotPaint.color = Theme.SHIFT_GOLD
            cueTrailPaint.color = Theme.SHIFT_GOLD
            invalidate()
        }

        fun getTargetRect(): RectF = RectF(targetRect)

        fun setSwipeCueVisible(visible: Boolean) {
            if (showSwipeCue != visible) {
                showSwipeCue = visible
                invalidate()
            }
        }

        fun setSpotlight(newRect: RectF, radius: Float, animate: Boolean) {
            cornerRadius = radius
            targetRect.set(newRect)
            rectAnimator?.cancel()
            if (!animate || drawRect.isEmpty) {
                drawRect.set(newRect)
                invalidate()
                return
            }
            startRect = RectF(drawRect)
            rectAnimator = ValueAnimator.ofFloat(0f, 1f).apply {
                duration = 230L
                interpolator = DecelerateInterpolator()
                addUpdateListener { anim ->
                    val f = anim.animatedValue as Float
                    drawRect.set(
                        lerp(startRect.left, targetRect.left, f),
                        lerp(startRect.top, targetRect.top, f),
                        lerp(startRect.right, targetRect.right, f),
                        lerp(startRect.bottom, targetRect.bottom, f)
                    )
                    invalidate()
                }
                start()
            }
        }

        fun startAnimations() {
            animationsRequested = true
            startRunningAnimators()
        }

        private fun startRunningAnimators() {
            if (!animationsRequested || windowVisibility != VISIBLE) return
            pulseAnimator?.cancel()
            pulseAnimator = ValueAnimator.ofFloat(0f, 1f, 0f).apply {
                duration = 1600L
                repeatCount = ValueAnimator.INFINITE
                interpolator = LinearInterpolator()
                addUpdateListener {
                    pulseT = it.animatedValue as Float
                    invalidate()
                }
                start()
            }
            swipeAnimator?.cancel()
            swipeAnimator = ValueAnimator.ofFloat(0f, 1f).apply {
                duration = 1450L
                repeatCount = ValueAnimator.INFINITE
                interpolator = DecelerateInterpolator()
                addUpdateListener {
                    swipeT = it.animatedValue as Float
                    if (showSwipeCue) invalidate()
                }
                start()
            }
        }

        fun stopAnimations() {
            animationsRequested = false
            cancelRunningAnimators()
        }

        private fun cancelRunningAnimators() {
            rectAnimator?.cancel()
            pulseAnimator?.cancel()
            swipeAnimator?.cancel()
        }

        override fun onWindowVisibilityChanged(visibility: Int) {
            super.onWindowVisibilityChanged(visibility)
            if (visibility == VISIBLE) {
                if (animationsRequested) startRunningAnimators()
            } else {
                cancelRunningAnimators()
            }
        }

        override fun onDetachedFromWindow() {
            stopAnimations()
            super.onDetachedFromWindow()
        }

        override fun onTouchEvent(event: MotionEvent): Boolean {
            if (event.actionMasked == MotionEvent.ACTION_DOWN && allowPassThrough(currentStepIndex)) {
                val pad = dp(6f)
                if (event.x >= targetRect.left - pad &&
                    event.x <= targetRect.right + pad &&
                    event.y >= targetRect.top - pad &&
                    event.y <= targetRect.bottom + pad
                ) {
                    // Let the real key underneath receive the complete swipe-up gesture!
                    return false
                }
            }
            // Swallow all other touches outside the tooltip card
            return true
        }

        override fun onDraw(canvas: Canvas) {
            super.onDraw(canvas)
            val w = width.toFloat()
            val h = height.toFloat()
            if (w <= 0f || h <= 0f) return

            // Hardware-accelerated EVEN_ODD cutout path (zero software bitmap allocation)
            scrimPath.reset()
            scrimPath.fillType = Path.FillType.EVEN_ODD
            scrimPath.addRect(0f, 0f, w, h, Path.Direction.CW)
            if (!drawRect.isEmpty) {
                scrimPath.addRoundRect(drawRect, cornerRadius, cornerRadius, Path.Direction.CW)
            }
            canvas.drawPath(scrimPath, scrimPaint)

            if (!drawRect.isEmpty) {
                // Outer soft glow pulse
                val expand = dp(3f + pulseT * 4f)
                ringPaint.color = Theme.ACCENT_PURPLE
                ringPaint.alpha = (95 - pulseT * 55).toInt().coerceIn(20, 120)
                ringPaint.strokeWidth = dp(2.2f)
                glowRect.set(
                    drawRect.left - expand,
                    drawRect.top - expand,
                    drawRect.right + expand,
                    drawRect.bottom + expand
                )
                canvas.drawRoundRect(glowRect, cornerRadius + expand * 0.6f, cornerRadius + expand * 0.6f, ringPaint)

                // Crisp primary border ring
                ringPaint.color = if (showSwipeCue) Theme.SHIFT_GOLD else Theme.ACCENT_PURPLE
                ringPaint.alpha = 240
                ringPaint.strokeWidth = dp(2.0f)
                canvas.drawRoundRect(drawRect, cornerRadius, cornerRadius, ringPaint)

                // Animated gold swipe-up cue on Step 0
                if (showSwipeCue) {
                    drawSwipeUpCue(canvas, drawRect)
                }
            }
        }

        private fun drawSwipeUpCue(canvas: Canvas, r: RectF) {
            val cx = r.centerX()
            val startY = r.bottom - r.height() * 0.24f
            val endY = r.top - dp(16f)
            val curY = lerp(startY, endY, min(1f, swipeT * 1.15f))
            val alphaF = when {
                swipeT < 0.15f -> swipeT / 0.15f
                swipeT > 0.78f -> (1f - swipeT) / 0.22f
                else -> 1f
            }.coerceIn(0f, 1f)

            val alpha = (alphaF * 255f).toInt()
            // Trail line
            cueTrailPaint.color = Theme.SHIFT_GOLD
            cueTrailPaint.alpha = (alpha * 0.68f).toInt()
            cueTrailPaint.strokeWidth = dp(3.0f)
            val tailY = min(startY, curY + dp(24f))
            canvas.drawLine(cx, tailY, cx, curY, cueTrailPaint)

            // Upward chevron above dot
            cueTrailPaint.alpha = alpha
            cueTrailPaint.strokeWidth = dp(2.4f)
            val chev = dp(6.5f)
            arrowPath.reset()
            arrowPath.moveTo(cx - chev, endY + chev * 1.1f)
            arrowPath.lineTo(cx, endY)
            arrowPath.lineTo(cx + chev, endY + chev * 1.1f)
            canvas.drawPath(arrowPath, cueTrailPaint)

            // Glowing touch dot
            cueDotPaint.color = Theme.SHIFT_GOLD
            cueDotPaint.alpha = (alpha * 0.35f).toInt()
            canvas.drawCircle(cx, curY, dp(12f), cueDotPaint)
            cueDotPaint.alpha = alpha
            canvas.drawCircle(cx, curY, dp(6.5f), cueDotPaint)
        }

        private fun lerp(a: Float, b: Float, t: Float): Float = a + (b - a) * t
    }
}
