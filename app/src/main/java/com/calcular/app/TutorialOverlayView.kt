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
 * Interactive spotlight onboarding tutorial overlay:
 * - Hardware-accelerated translucent scrim using `Path.FillType.EVEN_ODD` rounded cutout
 * - Pulsing luminous highlight ring around the active spotlight target
 * - Live animated swipe-up and tap gesture cues with selective pass-through touch
 * - Clear Spanish tooltip card with live action prompt (`tryPrompt`) transitioning to confirmation (`successText`)
 */
class TutorialOverlayView(context: Context) : FrameLayout(context) {

    enum class GestureCue { NONE, SWIPE_UP, TAP }

    data class StepTarget(
        val title: String,
        val body: String,
        val tryPrompt: String = "",
        val successText: String = "",
        val interactive: Boolean = false,
        val gestureCue: GestureCue = GestureCue.NONE,
        val cornerRadiusDp: Float = 14f,
        val padDp: Float = 5f,
        val autoAdvanceMs: Long = 1350L,
        val onEnter: (() -> Unit)? = null,
        val onExit: (() -> Unit)? = null,
        val rectProvider: () -> RectF?,
        val completedRectProvider: (() -> RectF?)? = null,
        val cueRectProvider: (() -> RectF?)? = null,
        val touchRectProvider: (() -> RectF?)? = null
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
    private val actionPill: TextView
    private val dotsRow: LinearLayout
    private val dotViews = ArrayList<View>(5)
    private val prevBtn: TextView
    private val nextBtn: TextView

    private var steps: List<StepTarget> = emptyList()
    private var currentStep = 0
    private val completedSteps = HashSet<Int>()
    private var topInsetPx = 0
    private var bottomInsetPx = 0
    private var leftInsetPx = 0
    private var rightInsetPx = 0

    private val autoAdvanceRunnable = Runnable {
        if (isOpen && completedSteps.contains(currentStep) && currentStep < steps.lastIndex) {
            goToStep(currentStep + 1)
        }
    }

    init {
        visibility = GONE
        isClickable = false
        isFocusable = true

        scrimView = SpotlightScrimView(context) { stepIdx ->
            val step = steps.getOrNull(stepIdx)
            step != null && step.interactive && !completedSteps.contains(stepIdx)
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

        // Header: Paso X de N  ...  Saltar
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

        actionPill = TextView(context).apply {
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.ACCENT_PURPLE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            gravity = Gravity.CENTER
            setPadding(dpInt(10f), dpInt(7f), dpInt(10f), dpInt(7f))
            background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(10f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
            visibility = GONE
        }
        card.addView(actionPill, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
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
        updateActionPill()
        prevBtn.setTextColor(Theme.TEXT_SECONDARY)
        prevBtn.background = Theme.roundedDrawable(Theme.PILL_IDLE_BG, dp(10f), dpInt(1f), Theme.PILL_IDLE_BORDER)
        nextBtn.setTextColor(Color.WHITE)
        nextBtn.background = Theme.gradientRoundedDrawable(Theme.EQUALS_START, Theme.EQUALS_END, dp(10f))
        updateDotsTheme()
        scrimView.applyTheme()
    }

    private fun rebuildDots() {
        dotsRow.removeAllViews()
        dotViews.clear()
        for (i in steps.indices) {
            val dot = View(context)
            dotViews.add(dot)
            dotsRow.addView(
                dot,
                LinearLayout.LayoutParams(dpInt(7f), dpInt(7f)).apply {
                    if (i < steps.lastIndex) rightMargin = dpInt(5f)
                }
            )
        }
    }

    private fun updateDotsTheme() {
        for (i in dotViews.indices) {
            val active = i == currentStep
            val done = completedSteps.contains(i)
            val lp = dotViews[i].layoutParams as LinearLayout.LayoutParams
            lp.width = dpInt(if (active) 18f else 7f)
            lp.height = dpInt(7f)
            dotViews[i].layoutParams = lp
            val fill = when {
                active -> Theme.ACCENT_PURPLE
                done -> Theme.SHIFT_GOLD
                else -> Theme.PILL_IDLE_BORDER
            }
            dotViews[i].background = Theme.roundedDrawable(fillColor = fill, radiusPx = dp(4f))
        }
    }

    private fun updateActionPill() {
        val step = steps.getOrNull(currentStep) ?: run {
            actionPill.visibility = GONE
            return
        }
        val completed = completedSteps.contains(currentStep)
        when {
            completed && step.successText.isNotEmpty() -> {
                actionPill.text = step.successText
                actionPill.setTextColor(Theme.SHIFT_GOLD)
                actionPill.background = Theme.roundedDrawable(Theme.SHIFT_BG, dp(10f), dpInt(1f), Theme.SHIFT_BORDER)
                actionPill.visibility = VISIBLE
            }
            !completed && step.tryPrompt.isNotEmpty() -> {
                actionPill.text = step.tryPrompt
                actionPill.setTextColor(if (step.gestureCue == GestureCue.SWIPE_UP) Theme.SHIFT_GOLD else Theme.ACCENT_PURPLE)
                val bg = if (step.gestureCue == GestureCue.SWIPE_UP) Theme.SHIFT_BG else Theme.ACCENT_PURPLE_SOFT
                val border = if (step.gestureCue == GestureCue.SWIPE_UP) Theme.SHIFT_BORDER else Theme.ACCENT_PURPLE_BORDER
                actionPill.background = Theme.roundedDrawable(bg, dp(10f), dpInt(1f), border)
                actionPill.visibility = VISIBLE
            }
            else -> {
                actionPill.visibility = GONE
            }
        }
    }

    fun applyInsets(topPx: Int, bottomPx: Int, leftPx: Int = 0, rightPx: Int = 0) {
        topInsetPx = topPx
        bottomInsetPx = bottomPx
        leftInsetPx = leftPx
        rightInsetPx = rightPx
        if (isOpen) {
            updateSpotlightAndCard(animateCutout = false)
        }
    }


    fun isOnStep(index: Int): Boolean = isOpen && currentStep == index

    fun setSteps(stepList: List<StepTarget>) {
        steps = stepList
        rebuildDots()
        updateDotsTheme()
    }

    fun start() {
        if (steps.isEmpty()) return
        removeCallbacks(autoAdvanceRunnable)
        animate().cancel()
        card.animate().cancel()
        scrimView.resetDrawRect()
        currentStep = 0
        completedSteps.clear()
        isOpen = true
        applyTheme()
        visibility = VISIBLE
        alpha = 0f
        animate().alpha(1f).setDuration(200L).setInterpolator(DecelerateInterpolator()).start()
        scrimView.startAnimations()
        post { goToStep(0, animateCutout = false, callExitPrev = false) }
    }

    fun notifyStepCompleted(stepIndex: Int) {
        if (!isOpen || currentStep != stepIndex || !completedSteps.add(stepIndex)) return
        val step = steps.getOrNull(stepIndex) ?: return
        Theme.performHaptic(this, HapticFeedbackConstants.CLOCK_TICK)
        updateActionPill()
        updateDotsTheme()
        scrimView.setGestureCue(GestureCue.NONE)
        if (step.completedRectProvider != null) {
            post { updateSpotlightAndCard(animateCutout = true) }
        } else {
            post { positionCardForCurrentSpotlight() }
        }
        removeCallbacks(autoAdvanceRunnable)
        if (step.autoAdvanceMs > 0L && currentStep < steps.lastIndex) {
            postDelayed(autoAdvanceRunnable, step.autoAdvanceMs)
        }
    }

    fun refreshSpotlight(animateCutout: Boolean = true) {
        if (!isOpen) return
        post { updateSpotlightAndCard(animateCutout = animateCutout) }
    }

    fun finish(skipped: Boolean) {
        if (!isOpen) return
        isOpen = false
        removeCallbacks(autoAdvanceRunnable)
        animate().cancel()
        card.animate().cancel()
        scrimView.stopAnimations()
        steps.getOrNull(currentStep)?.onExit?.invoke()
        animate().alpha(0f).setDuration(160L).withEndAction {
            if (!isOpen) visibility = GONE
        }.start()
        onFinished?.invoke(skipped)
    }

    override fun onDetachedFromWindow() {
        removeCallbacks(autoAdvanceRunnable)
        animate().cancel()
        card.animate().cancel()
        scrimView.stopAnimations()
        super.onDetachedFromWindow()
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        super.onLayout(changed, left, top, right, bottom)
        if (isOpen && changed) {
            post { updateSpotlightAndCard(animateCutout = false) }
        }
    }

    private fun goToStep(index: Int, animateCutout: Boolean = true, callExitPrev: Boolean = true) {
        if (steps.isEmpty()) return
        removeCallbacks(autoAdvanceRunnable)
        val nextIdx = index.coerceIn(0, steps.lastIndex)
        if (callExitPrev && nextIdx != currentStep) {
            steps.getOrNull(currentStep)?.onExit?.invoke()
        }
        currentStep = nextIdx
        val step = steps[currentStep]
        val completed = completedSteps.contains(currentStep)

        stepCounterText.text = "Paso ${currentStep + 1} de ${steps.size}"
        titleText.text = step.title
        bodyText.text = step.body

        updateActionPill()
        prevBtn.visibility = if (currentStep == 0) GONE else VISIBLE
        nextBtn.text = if (currentStep == steps.lastIndex) "¡Empezar!" else "Siguiente"

        updateDotsTheme()

        scrimView.currentStepIndex = currentStep
        scrimView.setGestureCue(if (completed) GestureCue.NONE else step.gestureCue)

        step.onEnter?.invoke()
        post {
            if (isOpen && currentStep == nextIdx) {
                updateSpotlightAndCard(animateCutout = animateCutout)
            }
        }
    }

    private fun updateSpotlightAndCard(animateCutout: Boolean) {
        val step = steps.getOrNull(currentStep) ?: return
        val completed = completedSteps.contains(currentStep)
        val rawRect = (if (completed) step.completedRectProvider?.invoke() else null)
            ?: step.rectProvider()
        val rect = if (rawRect != null) {
            val pad = dp(step.padDp)
            RectF(rawRect.left - pad, rawRect.top - pad, rawRect.right + pad, rawRect.bottom + pad)
        } else {
            RectF(width * 0.25f, height * 0.4f, width * 0.75f, height * 0.55f)
        }

        val cueRect = step.cueRectProvider?.invoke() ?: rect
        val touchRect = step.touchRectProvider?.invoke() ?: rect

        scrimView.setSpotlight(rect, cueRect, touchRect, dp(step.cornerRadiusDp), animateCutout)
        positionCardForSpotlight(rect, animate = animateCutout)
    }

    private fun positionCardForCurrentSpotlight() {
        val rect = scrimView.getTargetRect()
        positionCardForSpotlight(rect, animate = true)
    }

    private fun positionCardForSpotlight(spot: RectF, animate: Boolean = true) {
        if (width <= 0 || height <= 0) return
        val gap = dp(16f)
        val minX = leftInsetPx + dp(16f)
        val maxRight = width - rightInsetPx - dp(16f)
        val availW = (maxRight - minX).toInt().coerceAtLeast(100)
        val minY = topInsetPx + dp(12f)
        val maxBottom = height - bottomInsetPx - dp(12f)

        var targetW = availW.coerceAtMost(dpInt(480f))
        var wSpec = MeasureSpec.makeMeasureSpec(targetW, MeasureSpec.EXACTLY)
        val hSpec = MeasureSpec.makeMeasureSpec(height, MeasureSpec.AT_MOST)
        card.measure(wSpec, hSpec)
        var cardH = card.measuredHeight.toFloat()

        val spaceAbove = spot.top - gap - minY
        val spaceBelow = maxBottom - (spot.bottom + gap)

        val (finalX, finalY) = if (width > height && spaceAbove < cardH && spaceBelow < cardH) {
            val spaceLeft = spot.left - gap - minX
            val spaceRight = maxRight - (spot.right + gap)
            val widerSide = maxOf(spaceLeft, spaceRight)
            if (widerSide >= dp(240f)) {
                targetW = minOf(widerSide.toInt(), dpInt(360f)).coerceAtLeast(100)
                wSpec = MeasureSpec.makeMeasureSpec(targetW, MeasureSpec.EXACTLY)
                card.measure(wSpec, hSpec)
                cardH = card.measuredHeight.toFloat()
                val maxY = (maxBottom - cardH).coerceAtLeast(minY)
                val sideX = if (spaceRight >= spaceLeft) {
                    spot.right + gap
                } else {
                    spot.left - gap - targetW
                }.coerceIn(minX, (maxRight - targetW).coerceAtLeast(minX))
                val sideY = (spot.centerY() - cardH * 0.5f).coerceIn(minY, maxY)
                Pair(sideX, sideY)
            } else {
                val maxY = (maxBottom - cardH).coerceAtLeast(minY)
                val desiredY = if (spaceAbove >= spaceBelow && spot.centerY() > height * 0.42f) {
                    spot.top - gap - cardH
                } else {
                    spot.bottom + gap
                }
                val centeredX = minX + (availW - targetW) * 0.5f
                Pair(centeredX, desiredY.coerceIn(minY, maxY))
            }
        } else {
            val maxY = (maxBottom - cardH).coerceAtLeast(minY)
            val desiredY = if (spaceAbove >= cardH || (spaceAbove >= spaceBelow && spot.centerY() > height * 0.42f)) {
                spot.top - gap - cardH
            } else {
                spot.bottom + gap
            }
            val centeredX = minX + (availW - targetW) * 0.5f
            Pair(centeredX, desiredY.coerceIn(minY, maxY))
        }

        val lp = card.layoutParams as? LayoutParams
        if (lp != null && (lp.width != targetW || lp.leftMargin != 0 || lp.rightMargin != 0)) {
            lp.width = targetW
            lp.leftMargin = 0
            lp.rightMargin = 0
            card.layoutParams = lp
        }

        card.animate().cancel()
        if (!animate) {
            card.x = finalX
            card.y = finalY
        } else {
            card.animate()
                .x(finalX)
                .y(finalY)
                .setDuration(200L)
                .setInterpolator(DecelerateInterpolator())
                .start()
        }
    }

    /**
     * Helper to compute a view's bounding RectF in the coordinate space of [relativeTo].
     */
    companion object {
        fun rectOf(view: View, relativeTo: View): RectF? {
            if (!view.isShown || view.width <= 0 || view.height <= 0 || view.visibility != VISIBLE) return null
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
        private var gestureCue = GestureCue.NONE
        private var animationsRequested = false

        private val density = context.resources.displayMetrics.density
        private fun dp(v: Float): Float = v * density

        private val targetRect = RectF()
        private val cueRect = RectF()
        private val touchRect = RectF()
        private val drawRect = RectF()
        private var startRect = RectF()
        private val glowRect = RectF()
        private var cornerRadius = dp(14f)
        private var rectAnimator: ValueAnimator? = null

        private var pulseT = 0f
        private var pulseAnimator: ValueAnimator? = null

        private var cueT = 0f
        private var cueAnimator: ValueAnimator? = null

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

        fun resetDrawRect() {
            rectAnimator?.cancel()
            drawRect.setEmpty()
            invalidate()
        }

        fun setGestureCue(cue: GestureCue) {
            if (gestureCue != cue) {
                gestureCue = cue
                syncCueAnimator()
                invalidate()
            }
        }

        fun setSpotlight(
            newRect: RectF,
            newCueRect: RectF,
            newTouchRect: RectF,
            radius: Float,
            animate: Boolean
        ) {
            cornerRadius = radius
            targetRect.set(newRect)
            cueRect.set(newCueRect)
            touchRect.set(newTouchRect)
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
            syncCueAnimator()
        }

        private fun syncCueAnimator() {
            if (gestureCue != GestureCue.NONE && animationsRequested && windowVisibility == VISIBLE) {
                if (cueAnimator?.isRunning == true) return
                cueAnimator?.cancel()
                cueAnimator = ValueAnimator.ofFloat(0f, 1f).apply {
                    duration = 1450L
                    repeatCount = ValueAnimator.INFINITE
                    interpolator = DecelerateInterpolator()
                    addUpdateListener {
                        cueT = it.animatedValue as Float
                        invalidate()
                    }
                    start()
                }
            } else {
                cueAnimator?.cancel()
                cueAnimator = null
            }
        }

        fun stopAnimations() {
            animationsRequested = false
            cancelRunningAnimators()
        }

        private fun cancelRunningAnimators() {
            rectAnimator?.cancel()
            pulseAnimator?.cancel()
            cueAnimator?.cancel()
            cueAnimator = null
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
                val pad = dp(8f)
                if (event.x >= touchRect.left - pad &&
                    event.x <= touchRect.right + pad &&
                    event.y >= touchRect.top - pad &&
                    event.y <= touchRect.bottom + pad
                ) {
                    // Let the real control underneath receive the full tap/swipe gesture
                    return false
                }
            }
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
                val isGoldCue = gestureCue == GestureCue.SWIPE_UP
                val accent = if (isGoldCue) Theme.SHIFT_GOLD else Theme.ACCENT_PURPLE

                // Outer soft glow pulse
                val expand = dp(3f + pulseT * 4f)
                ringPaint.color = accent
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
                ringPaint.color = accent
                ringPaint.alpha = 240
                ringPaint.strokeWidth = dp(2.0f)
                canvas.drawRoundRect(drawRect, cornerRadius, cornerRadius, ringPaint)

                val activeCueRect = if (!cueRect.isEmpty) cueRect else drawRect
                when (gestureCue) {
                    GestureCue.SWIPE_UP -> drawSwipeUpCue(canvas, activeCueRect)
                    GestureCue.TAP -> drawTapCue(canvas, activeCueRect)
                    GestureCue.NONE -> {}
                }
            }
        }

        private fun drawSwipeUpCue(canvas: Canvas, r: RectF) {
            val cx = r.centerX()
            val startY = r.bottom - r.height() * 0.24f
            val endY = r.top - dp(16f)
            val curY = lerp(startY, endY, min(1f, cueT * 1.15f))
            val alphaF = when {
                cueT < 0.15f -> cueT / 0.15f
                cueT > 0.78f -> (1f - cueT) / 0.22f
                else -> 1f
            }.coerceIn(0f, 1f)

            val alpha = (alphaF * 255f).toInt()
            cueTrailPaint.color = Theme.SHIFT_GOLD
            cueTrailPaint.alpha = (alpha * 0.68f).toInt()
            cueTrailPaint.strokeWidth = dp(3.0f)
            val tailY = min(startY, curY + dp(24f))
            canvas.drawLine(cx, tailY, cx, curY, cueTrailPaint)

            cueTrailPaint.alpha = alpha
            cueTrailPaint.strokeWidth = dp(2.4f)
            val chev = dp(6.5f)
            arrowPath.reset()
            arrowPath.moveTo(cx - chev, endY + chev * 1.1f)
            arrowPath.lineTo(cx, endY)
            arrowPath.lineTo(cx + chev, endY + chev * 1.1f)
            canvas.drawPath(arrowPath, cueTrailPaint)

            cueDotPaint.color = Theme.SHIFT_GOLD
            cueDotPaint.alpha = (alpha * 0.35f).toInt()
            canvas.drawCircle(cx, curY, dp(12f), cueDotPaint)
            cueDotPaint.alpha = alpha
            canvas.drawCircle(cx, curY, dp(6.5f), cueDotPaint)
        }

        private fun drawTapCue(canvas: Canvas, r: RectF) {
            val cx = r.centerX()
            val cy = r.centerY()
            val rippleR = lerp(dp(8f), dp(25f), cueT)
            val rippleAlpha = ((1f - cueT) * 210f).toInt().coerceIn(0, 210)
            val dotPulse = if (cueT < 0.3f) lerp(1.0f, 0.78f, cueT / 0.3f) else lerp(0.78f, 1.0f, (cueT - 0.3f) / 0.7f)

            cueTrailPaint.color = Theme.ACCENT_PURPLE
            cueTrailPaint.alpha = rippleAlpha
            cueTrailPaint.strokeWidth = dp(2.4f)
            canvas.drawCircle(cx, cy, rippleR, cueTrailPaint)

            cueDotPaint.color = Theme.ACCENT_PURPLE
            cueDotPaint.alpha = 88
            canvas.drawCircle(cx, cy, dp(12f) * dotPulse, cueDotPaint)
            cueDotPaint.alpha = 240
            canvas.drawCircle(cx, cy, dp(5.8f) * dotPulse, cueDotPaint)
        }

        private fun lerp(a: Float, b: Float, t: Float): Float = a + (b - a) * t
    }
}
