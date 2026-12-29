package com.calcular.app

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewTreeObserver
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import java.text.DecimalFormatSymbols
import java.util.Locale

class MainActivity : Activity() {

    companion object {
        private const val PREFS_NAME = "calcular_v2_prefs"
        private const val KEY_DECIMAL_SEP = "decimal_separator"
        private const val KEY_PREFER_DEC = "prefer_decimals"
        private const val KEY_ALLOW_DENOM_RADICALS = "allow_denom_radicals"
        private const val KEY_ANGLE_MODE = "angle_mode"
        private const val KEY_CALC_MODE = "calc_mode"
        private const val KEY_ROUNDING_MODE = "rounding_mode"
        private const val KEY_HISTORY = "serialized_history"
        private const val KEY_SESSION_STATE = "session_state_v32"
        private const val KEY_THEME = "app_theme"
        private const val KEY_HAPTICS = "haptics_enabled"
        private const val KEY_HAPTIC_STRENGTH = "haptic_strength"
        private const val KEY_THOUSANDS_GROUPING = "thousands_grouping"
        private const val KEY_TUTORIAL_SEEN = "tutorial_v331_seen"
        private const val STATE_SESSION_BUNDLE = "bundle_session_state"
    }

    private val engine = RustEngine()
    private lateinit var prefs: SharedPreferences

    private var activeTheme: AppTheme = AppTheme.DARK_PURPLE
    private var swallowStoCancelGesture: Boolean = false

    private lateinit var rootFrame: FrameLayout
    private lateinit var mainContent: LinearLayout
    private lateinit var displayCard: DisplayCardView
    private lateinit var displayBodyHost: FrameLayout
    private lateinit var topBarView: View

    // Top bar pills & actions
    private lateinit var anglePill: TextView
    private lateinit var modePill: TextView
    private lateinit var memChip: TextView
    private lateinit var fixChip: TextView
    private lateinit var pasteBtn: VectorIconButton
    private lateinit var historyBtn: VectorIconButton
    private lateinit var settingsBtn: VectorIconButton
    private var lastModePillCmplx: Boolean? = null

    // Display & Keypad
    private lateinit var calcStack: LinearLayout
    private lateinit var systemsModeView: SystemsModeView
    private lateinit var mathDisplayView: MathDisplayView
    private lateinit var resultDivider: View
    private lateinit var resultHost: FrameLayout
    private lateinit var mathResultView: MathResultView
    private lateinit var equationSolutionsView: EquationSolutionsView
    private lateinit var keypadView: KeypadView
    private var showingSolutionsLayout: Boolean = false
    private var showingSystemLayout: Boolean = false
    private var isLandscapeLayout: Boolean = false

    // Subtle non-blocking loading / cancel pill for heavy async ops (>150ms)
    private lateinit var loadingPill: LinearLayout
    private lateinit var loadingLabel: TextView
    private lateinit var loadingCancelBtn: TextView
    private var activeAsyncGen: Long = -1L

    // Overlays & Sheets
    private lateinit var funcDismissLayer: View
    private lateinit var funcPopupBar: FuncPopupBar
    private lateinit var graphTableSheet: GraphTableSheetView
    private lateinit var pasteDismissLayer: View
    private lateinit var pasteBubble: TextView
    private lateinit var copyFormatOverlay: CopyFormatOverlayView
    private lateinit var storeVarOverlay: StoreVarOverlayView
    private lateinit var variablesSheet: VariablesSheetView
    private lateinit var constantsSheet: ConstantsSheetView
    private lateinit var historySheet: HistorySheetView
    private lateinit var settingsSheet: SettingsSheetView
    private lateinit var tutorialOverlay: TutorialOverlayView
    private lateinit var toastView: TextView

    private var currentState: EngineState = EngineState()
    private var lastPersistedHistory: String = ""
    private var lastPersistedSession: String = ""
    private var lastPersistedIndicators: Indicators? = null
    private var lastConstantsSeparator: String = ""
    private var legacyImeListener: ViewTreeObserver.OnGlobalLayoutListener? = null

    private val startTutorialRunnable = Runnable {
        if (!isFinishing && !isDestroyed) {
            startTutorial()
        }
    }

    private val loadingSpinnerRunnable = Runnable {
        if (!isFinishing && !isDestroyed && activeAsyncGen != -1L) {
            loadingPill.visibility = View.VISIBLE
            loadingPill.alpha = 0f
            loadingPill.animate().alpha(1f).setDuration(120L).start()
        }
    }

    private val hideToastRunnable = Runnable {
        toastView.animate()
            .alpha(0f)
            .translationY(dp(10f))
            .setDuration(180L)
            .withEndAction { toastView.visibility = View.GONE }
            .start()
    }

    private fun dp(v: Float): Float = Theme.dp(this, v)
    private fun dpInt(v: Float): Int = Theme.dpInt(this, v)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        AppFonts.init(assets)
        prefs = getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

        // Apply saved theme & preferences BEFORE inflating any views
        activeTheme = AppTheme.fromKey(prefs.getString(KEY_THEME, null))
        Theme.hapticsEnabled = prefs.getBoolean(KEY_HAPTICS, true)
        Theme.hapticStrength = HapticStrength.fromKey(prefs.getString(KEY_HAPTIC_STRENGTH, null))
        Theme.thousandsGroupingEnabled = prefs.getBoolean(KEY_THOUSANDS_GROUPING, true)
        Theme.apply(this, activeTheme)

        isLandscapeLayout = resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE

        buildUi()
        setContentView(rootFrame)
        setupSystemBars()
        updateSystemBarAppearance()

        initEngineAndRestoreState(savedInstanceState)

        if (!prefs.getBoolean(KEY_TUTORIAL_SEEN, false)) {
            rootFrame.post(startTutorialRunnable)
        }
    }

    private fun hasAnyOverlayOpen(): Boolean {
        return tutorialOverlay.isOpen ||
            storeVarOverlay.isOpen ||
            copyFormatOverlay.isOpen ||
            pasteBubble.visibility == View.VISIBLE ||
            funcPopupBar.isOpen ||
            graphTableSheet.isOpen ||
            constantsSheet.isOpen ||
            variablesSheet.isOpen ||
            settingsSheet.isOpen ||
            historySheet.isOpen
    }

    override fun dispatchTouchEvent(ev: MotionEvent): Boolean {
        if (swallowStoCancelGesture) {
            if (ev.actionMasked == MotionEvent.ACTION_UP || ev.actionMasked == MotionEvent.ACTION_CANCEL) {
                swallowStoCancelGesture = false
            }
            return true
        }
        if (!tutorialOverlay.isOpen && ::keypadView.isInitialized && keypadView.isStoMode && ev.actionMasked == MotionEvent.ACTION_DOWN) {
            if (hasAnyOverlayOpen() || !keypadView.isPointOnStoTarget(ev.rawX, ev.rawY)) {
                keypadView.setStoMode(false)
                swallowStoCancelGesture = true
                return true
            }
        }
        return super.dispatchTouchEvent(ev)
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        keypadView.setStoMode(false)
        funcPopupBar.close()
        dismissPasteBubble()

        val landscape = newConfig.orientation == Configuration.ORIENTATION_LANDSCAPE
        applyOrientationLayout(landscape = landscape, inSystems = showingSystemLayout)

        if (activeTheme == AppTheme.DYNAMIC) {
            applyCurrentTheme()
        }
    }

    override fun onPause() {
        super.onPause()
        persistSessionStateIfIdle()
    }

    override fun onStop() {
        super.onStop()
        persistSessionStateIfIdle()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        if (!engine.isBusy) {
            val snapshot = engine.exportSessionState()
            if (snapshot.isNotEmpty()) {
                outState.putString(STATE_SESSION_BUNDLE, snapshot)
            }
        }
    }

    private fun persistSessionStateIfIdle() {
        if (engine.isBusy) return
        val session = engine.exportSessionState()
        if (session.isNotEmpty() && session != lastPersistedSession) {
            lastPersistedSession = session
            prefs.edit().putString(KEY_SESSION_STATE, session).apply()
        }
    }

    private fun buildUi() {
        rootFrame = FrameLayout(this).apply {
            setBackgroundColor(Theme.BG)
        }

        mainContent = LinearLayout(this).apply {
            orientation = if (isLandscapeLayout) LinearLayout.HORIZONTAL else LinearLayout.VERTICAL
            setBackgroundColor(Theme.BG)
            clipChildren = false
            clipToPadding = false
        }
        rootFrame.addView(
            mainContent,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        rootFrame.addOnLayoutChangeListener { _, left, top, right, bottom, oldLeft, oldTop, oldRight, oldBottom ->
            val w = right - left
            val h = bottom - top
            val oldW = oldRight - oldLeft
            val oldH = oldBottom - oldTop
            if (w > 0 && h > 0 && (w != oldW || h != oldH)) {
                val nowLandscape = w > h
                if (nowLandscape != isLandscapeLayout) {
                    rootFrame.post {
                        applyOrientationLayout(landscape = nowLandscape, inSystems = showingSystemLayout)
                    }
                }
            }
        }

        // 1. Display Card
        displayCard = DisplayCardView(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dpInt(4f), dpInt(4f), dpInt(4f), dpInt(4f))
        }

        topBarView = buildDisplayTopBar()
        displayCard.addView(
            topBarView,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        )

        displayBodyHost = FrameLayout(this)

        calcStack = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
        }

        mathDisplayView = MathDisplayView(this).apply {
            onSetCursor = { slotId, offset ->
                funcPopupBar.close()
                dismissPasteBubble()
                dispatchStateAction { engine.setCursor(slotId, offset) }
            }
            onLongPressPaste = { rawX, rawY ->
                funcPopupBar.close()
                showPasteBubbleAt(rawX, rawY)
            }
        }
        resultDivider = View(this).apply {
            setBackgroundColor(Theme.DIVIDER)
            visibility = View.INVISIBLE
        }

        resultHost = FrameLayout(this)

        mathResultView = MathResultView(this).apply {
            onCopyResult = { text -> copyToClipboard(text) }
            onLongPressCopy = { plain, latex, typst ->
                showCopyOverlay(plain, latex, typst, target = "current")
            }
            onToggleSd = {
                dispatchStateAction { engine.toggleSd() }
                if (tutorialOverlay.isOnStep(1)) {
                    tutorialOverlay.notifyStepCompleted(1)
                }
            }
            onTogglePolar = { dispatchStateAction { engine.togglePolar() } }
        }
        equationSolutionsView = EquationSolutionsView(this).apply {
            visibility = View.GONE
            onCopyText = { text -> copyToClipboard(text) }
            onLongPressCopy = { plain, latex, typst ->
                showCopyOverlay(plain, latex, typst, target = "current")
            }
            onUseAsAns = { idx ->
                dispatchStateAction { engine.useSolutionAsAns(idx) }
            }
            onStoreSolutionToVar = { idx, label ->
                dismissPasteBubble()
                storeVarOverlay.show(label, currentState.variables) { v ->
                    dispatchStateAction { engine.storeSolutionVar(idx, v) }
                }
            }
            onToggleSd = { dispatchStateAction { engine.toggleSd() } }
        }

        resultHost.addView(
            mathResultView,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )
        resultHost.addView(
            equationSolutionsView,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        calcStack.addView(
            mathDisplayView,
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1.38f)
        )
        calcStack.addView(
            resultDivider,
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dpInt(1f)).apply {
                leftMargin = dpInt(12f)
                rightMargin = dpInt(12f)
            }
        )
        calcStack.addView(
            resultHost,
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 0.84f)
        )

        displayBodyHost.addView(
            calcStack,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        // Integrated touch-first SystemsModeView (zero EditText / zero soft keyboard)
        systemsModeView = SystemsModeView(this).apply {
            visibility = View.GONE
            onSelectEq = { idx ->
                funcPopupBar.close()
                dismissPasteBubble()
                dispatchStateAction { engine.systemSelectEq(idx) }
            }
            onSetCursor = { slotId, offset ->
                funcPopupBar.close()
                dismissPasteBubble()
                dispatchStateAction { engine.setCursor(slotId, offset) }
            }
            onRemoveEq = { idx ->
                dispatchStateAction { engine.systemRemoveEq(idx) }
            }
            onClear = {
                dispatchStateAction { engine.systemClear() }
            }
            onExit = {
                dispatchStateAction { engine.exitSystemMode() }
            }
            onToggleSd = {
                dispatchStateAction { engine.systemToggleSd() }
            }
            onUseAsAns = { setIndex, varIndex ->
                dispatchStateAction { engine.useSystemSolutionAsAns(setIndex, varIndex) }
            }
            onStoreSolutionToVar = { setIndex, varIndex, label ->
                dismissPasteBubble()
                storeVarOverlay.show(label, currentState.variables) { v ->
                    dispatchStateAction { engine.storeSystemSolutionVar(setIndex, varIndex, v) }
                }
            }
            onLongPressPaste = { rawX, rawY ->
                funcPopupBar.close()
                showPasteBubbleAt(rawX, rawY)
            }
            onCopyText = { text -> copyToClipboard(text) }
            onLongPressCopy = { plain, latex, typst ->
                showCopyOverlay(plain, latex, typst, target = "system")
            }
        }
        displayBodyHost.addView(
            systemsModeView,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        // Subtle non-blocking spinner + cancel pill when async eval takes >150ms
        loadingPill = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            elevation = dp(6f)
            setPadding(dpInt(12f), dpInt(6f), dpInt(8f), dpInt(6f))
            background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(16f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
            visibility = View.GONE
            isClickable = true
        }
        val spinner = ProgressBar(this, null, android.R.attr.progressBarStyleSmall).apply {
            isIndeterminate = true
        }
        loadingLabel = TextView(this).apply {
            text = "Calculando…"
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
            setPadding(dpInt(7f), 0, dpInt(10f), 0)
        }
        loadingCancelBtn = TextView(this).apply {
            text = "Cancelar"
            typeface = AppFonts.sansBold
            setTextColor(Theme.ACTION_TEXT)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            setPadding(dpInt(9f), dpInt(3.5f), dpInt(9f), dpInt(3.5f))
            background = Theme.roundedDrawable(Theme.ACTION_KEY, dp(10f), dpInt(1f), Theme.ACTION_KEY_RIM)
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                cancelActiveAsyncOp()
            }
        }
        loadingPill.addView(spinner, LinearLayout.LayoutParams(dpInt(16f), dpInt(16f)))
        loadingPill.addView(loadingLabel, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        loadingPill.addView(loadingCancelBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT))

        displayBodyHost.addView(
            loadingPill,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL
            ).apply {
                bottomMargin = dpInt(8f)
            }
        )

        displayCard.addView(
            displayBodyHost,
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f)
        )

        mainContent.addView(displayCard)

        // 2. Touch-First Spacious Keypad
        keypadView = KeypadView(this).apply {
            onKeyPress = { keyCode ->
                funcPopupBar.close()
                dismissPasteBubble()
                if (keyCode == "key_equals") {
                    dispatchHeavyStateAction(action = { engine.handleKey(keyCode) })
                } else {
                    dispatchStateAction { engine.handleKey(keyCode) }
                }
            }
            onOpenSystems = {
                setStoMode(false)
                funcPopupBar.close()
                dismissPasteBubble()
                dispatchStateAction { engine.enterSystemMode() }
            }
            onAddSystemEq = {
                funcPopupBar.close()
                dismissPasteBubble()
                dispatchStateAction { engine.systemAddEq() }
            }
            onOpenVariables = {
                if (!tutorialOverlay.isOpen) {
                    funcPopupBar.close()
                    dismissPasteBubble()
                    variablesSheet.updateVariables(currentState.variables)
                    variablesSheet.open()
                }
            }
            onToggleStoMode = {
                funcPopupBar.close()
                dismissPasteBubble()
                if (currentState.indicators.shift) {
                    dispatchStateAction { engine.handleKey("key_shift") }
                }
                val activate = !isStoMode
                setStoMode(activate)
                if (activate && tutorialOverlay.isOnStep(2)) {
                    tutorialOverlay.notifyStepCompleted(2)
                }
            }
            onStoreToVar = { varName ->
                setStoMode(false)
                dispatchStateAction { engine.storeVar(varName) }
            }
            onOpenConstants = {
                funcPopupBar.close()
                dismissPasteBubble()
                refreshPhysicalConstants(currentState.indicators.decimalSeparator)
                constantsSheet.open()
            }
            onToggleFunc = {
                dismissPasteBubble()
                toggleFuncBar()
                if (tutorialOverlay.isOnStep(3) && funcPopupBar.isOpen) {
                    funcPopupBar.post { tutorialOverlay.notifyStepCompleted(3) }
                }
            }
            onToggleEng = { dir ->
                funcPopupBar.close()
                dismissPasteBubble()
                dispatchStateAction { engine.toggleEng(dir) }
            }
            onSecondaryGestureTriggered = {
                if (tutorialOverlay.isOnStep(0)) {
                    tutorialOverlay.notifyStepCompleted(0)
                }
            }
        }
        mainContent.addView(keypadView)

        applyOrientationLayout(landscape = isLandscapeLayout, inSystems = false, force = true)

        // 3. Inline Floating FuncPopupBar (f(x))
        funcDismissLayer = View(this).apply {
            setBackgroundColor(Color.TRANSPARENT)
            visibility = View.GONE
            setOnClickListener { funcPopupBar.close() }
        }
        rootFrame.addView(
            funcDismissLayer,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        funcPopupBar = FuncPopupBar(this).apply {
            onSelectKey = { keyCode ->
                dispatchStateAction { engine.handleKey(keyCode) }
            }
            onToggleFact = {
                close()
                dispatchStateAction { engine.toggleFact() }
            }
            onOpenGraph = {
                openGraphTableSheet()
            }
            onVisibilityChanged = { open ->
                funcDismissLayer.visibility = if (open) View.VISIBLE else View.GONE
                keypadView.setFuncOpen(open)
            }
        }
        rootFrame.addView(
            funcPopupBar,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM
            ).apply {
                leftMargin = dpInt(10f)
                rightMargin = dpInt(10f)
            }
        )

        // 4. Interactive Graph & Table Sheet
        graphTableSheet = GraphTableSheetView(this).apply {
            onRequestGraph = { start, end, plotPoints ->
                engine.runAsync(
                    cancelPrevious = true,
                    work = {
                        val step = ((end - start) / 10.0).coerceAtLeast(1e-12)
                        engine.evalTable(
                            start = start,
                            end = end,
                            step = step,
                            plotPoints = plotPoints,
                            mode = "graph"
                        )
                    },
                    onResult = { res ->
                        if (graphTableSheet.isOpen) {
                            graphTableSheet.updateGraphResult(res)
                        }
                    },
                    onError = { msg ->
                        if (graphTableSheet.isOpen) {
                            graphTableSheet.showError(msg)
                        }
                    }
                )
            }
            onRequestTable = { start, end, step, startExpr, endExpr, stepExpr ->
                engine.runAsync(
                    cancelPrevious = true,
                    work = {
                        engine.evalTable(
                            start = start,
                            end = end,
                            step = step,
                            plotPoints = 17,
                            mode = "table",
                            startExpr = startExpr,
                            endExpr = endExpr,
                            stepExpr = stepExpr
                        )
                    },
                    onResult = { res ->
                        if (graphTableSheet.isOpen) {
                            graphTableSheet.updateTableResult(res)
                        }
                    },
                    onError = { msg ->
                        if (graphTableSheet.isOpen) {
                            graphTableSheet.showError(msg)
                        }
                    }
                )
            }
            onRequestPoint = { x, callback ->
                engine.runTraceAsync(
                    work = { engine.evalPoint(x) },
                    onResult = { pt ->
                        if (graphTableSheet.isOpen) {
                            callback(pt)
                        }
                    }
                )
            }
            onCopyText = { text -> copyToClipboard(text) }
        }
        rootFrame.addView(
            graphTableSheet,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        // 5. Variables & Memory Sheet (A-F, X, Y, M)
        variablesSheet = VariablesSheetView(this).apply {
            onInsertVar = { name ->
                dispatchStateAction { engine.insertVar(name) }
            }
            onStoreVar = { name ->
                dispatchStateAction { engine.storeVar(name) }
            }
            onClearVar = { name ->
                dispatchStateAction { engine.clearVar(name) }
            }
        }
        rootFrame.addView(
            variablesSheet,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        // 6. Searchable 40 Physical Constants Sheet (CODATA from Rust)
        constantsSheet = ConstantsSheetView(this).apply {
            onSelectConstant = { index ->
                dispatchStateAction { engine.insertConst(index) }
            }
        }
        rootFrame.addView(
            constantsSheet,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        // 7. Visual History Bottom Sheet
        historySheet = HistorySheetView(this).apply {
            onSelectHistory = { idx ->
                dispatchStateAction { engine.selectHistory(idx, enterEdit = false) }
            }
            onCopyText = { text -> copyToClipboard(text) }
            onLongPressCopy = { index, plain, latex, typst ->
                showCopyOverlay(plain, latex, typst, target = "history", historyIndex = index)
            }
            onClearHistory = {
                dispatchStateAction { engine.clearHistory() }
            }
            onInsertHistoryResult = { idx, setIdx, solIdx ->
                dispatchStateAction { engine.insertHistoryResult(idx, setIdx, solIdx) }
            }
        }
        rootFrame.addView(
            historySheet,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        // 8. Spanish Settings Bottom Sheet
        settingsSheet = SettingsSheetView(this).apply {
            onThemeChanged = { newTheme ->
                if (activeTheme != newTheme) {
                    activeTheme = newTheme
                    prefs.edit().putString(KEY_THEME, newTheme.key).apply()
                    applyCurrentTheme()
                }
            }
            onHapticsChanged = { enabled ->
                Theme.hapticsEnabled = enabled
                prefs.edit().putBoolean(KEY_HAPTICS, enabled).apply()
            }
            onHapticStrengthChanged = { strength ->
                Theme.hapticStrength = strength
                prefs.edit().putString(KEY_HAPTIC_STRENGTH, strength.key).apply()
            }
            onThousandsGroupingChanged = { enabled ->
                Theme.thousandsGroupingEnabled = enabled
                prefs.edit().putBoolean(KEY_THOUSANDS_GROUPING, enabled).apply()
                mathDisplayView.applyTheme()
                mathResultView.applyTheme()
                equationSolutionsView.applyTheme()
                systemsModeView.applyTheme()
                if (variablesSheet.isOpen) {
                    variablesSheet.updateVariables(currentState.variables)
                }
                applyState(currentState, persist = false)
            }
            onDecimalSeparatorChanged = { sep ->
                dispatchStateAction { engine.setSettings(decimalSeparator = sep) }
            }
            onPreferDecimalsChanged = { pref ->
                dispatchStateAction { engine.setSettings(preferDecimals = pref) }
            }
            onAllowDenomRadicalsChanged = { allow ->
                dispatchStateAction { engine.setSettings(allowDenomRadicals = allow) }
            }
            onAngleModeChanged = { angle ->
                dispatchStateAction { engine.setSettings(angleMode = angle) }
            }
            onCalcModeChanged = { mode ->
                dispatchStateAction { engine.setSettings(calcMode = mode) }
            }
            onRoundingModeChanged = { rounding ->
                dispatchStateAction { engine.setSettings(roundingMode = rounding) }
            }
            onReplayTutorial = {
                rootFrame.removeCallbacks(startTutorialRunnable)
                rootFrame.postDelayed(startTutorialRunnable, 180L)
            }
            onOpenUrl = { url -> openExternalUrl(url) }
        }
        rootFrame.addView(
            settingsSheet,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        // 9. Floating Long-Press "Pegar" Pill Bubble
        pasteDismissLayer = View(this).apply {
            setBackgroundColor(Color.TRANSPARENT)
            visibility = View.GONE
            setOnClickListener { dismissPasteBubble() }
        }
        rootFrame.addView(
            pasteDismissLayer,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )
        pasteBubble = TextView(this).apply {
            text = "Pegar"
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
            elevation = dp(10f)
            setPadding(dpInt(18f), dpInt(9f), dpInt(18f), dpInt(9f))
            background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(18f), dpInt(1.2f), Theme.ACCENT_PURPLE)
            visibility = View.GONE
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                dismissPasteBubble()
                performPasteFromClipboard()
            }
        }
        rootFrame.addView(
            pasteBubble,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.TOP or Gravity.START
            )
        )

        // 10. Copy Format Picker Overlay (Texto / LaTeX / Typst)
        copyFormatOverlay = CopyFormatOverlayView(this).apply {
            onCopyFormat = { formatLabel, text ->
                copyToClipboard(text, labelPrefix = formatLabel)
            }
        }
        rootFrame.addView(
            copyFormatOverlay,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        // 10b. Quick Variable Picker Overlay for Equation/System Solutions
        storeVarOverlay = StoreVarOverlayView(this)
        rootFrame.addView(
            storeVarOverlay,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        // 11. Floating Toast
        toastView = TextView(this).apply {
            typeface = AppFonts.sansSemiBold
            setTextColor(Theme.TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            setPadding(dpInt(16f), dpInt(9f), dpInt(16f), dpInt(9f))
            background = Theme.roundedDrawable(Theme.TOAST_BG, dp(20f), dpInt(1f), Theme.TOAST_BORDER)
            visibility = View.GONE
            alpha = 0f
            elevation = dp(16f)
        }
        rootFrame.addView(
            toastView,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL
            ).apply {
                bottomMargin = dpInt(34f)
                leftMargin = dpInt(24f)
                rightMargin = dpInt(24f)
            }
        )

        // 12. Interactive 5-Step Spotlight Tutorial Overlay (always top-most)
        tutorialOverlay = TutorialOverlayView(this).apply {
            setSteps(buildTutorialSteps())
            onFinished = {
                prefs.edit().putBoolean(KEY_TUTORIAL_SEEN, true).apply()
                restoreTutorialSnapshot()
            }
        }
        rootFrame.addView(
            tutorialOverlay,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )
    }

    private fun applyOrientationLayout(landscape: Boolean, inSystems: Boolean, force: Boolean = false) {
        if (!force && landscape == isLandscapeLayout && inSystems == showingSystemLayout) return
        if (::funcPopupBar.isInitialized) {
            funcPopupBar.close()
        }
        if (::pasteBubble.isInitialized) {
            dismissPasteBubble()
        }
        isLandscapeLayout = landscape
        showingSystemLayout = inSystems

        mainContent.orientation = if (landscape) LinearLayout.HORIZONTAL else LinearLayout.VERTICAL

        val displayLp = if (landscape) {
            LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.MATCH_PARENT, if (inSystems) 0.46f else 0.42f).apply {
                leftMargin = dpInt(10f)
                rightMargin = dpInt(4f)
                topMargin = dpInt(6f)
                bottomMargin = dpInt(6f)
            }
        } else {
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, if (inSystems) 0.43f else 0.35f).apply {
                leftMargin = dpInt(10f)
                rightMargin = dpInt(10f)
                topMargin = dpInt(6f)
                bottomMargin = dpInt(4f)
            }
        }
        displayCard.layoutParams = displayLp

        val keypadLp = if (landscape) {
            LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.MATCH_PARENT, if (inSystems) 0.54f else 0.58f)
        } else {
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, if (inSystems) 0.57f else 0.65f)
        }
        keypadView.layoutParams = keypadLp

        if (::tutorialOverlay.isInitialized && tutorialOverlay.isOpen) {
            tutorialOverlay.refreshSpotlight(animateCutout = false)
        }
    }

    private fun applyCurrentTheme() {
        Theme.apply(this, activeTheme)
        updateSystemBarAppearance()

        rootFrame.setBackgroundColor(Theme.BG)
        mainContent.setBackgroundColor(Theme.BG)
        displayCard.applyTheme()
        resultDivider.setBackgroundColor(Theme.DIVIDER)

        anglePill.setTextColor(Theme.ACCENT_PURPLE)
        anglePill.background = Theme.roundedDrawable(Theme.PILL_IDLE_BG, dp(8f), dpInt(1f), Theme.PILL_IDLE_BORDER)

        applyModePillStyle(currentState.indicators.cmplx, force = true)

        fixChip.setTextColor(Theme.ACCENT_PURPLE)
        fixChip.background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(8f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)

        memChip.setTextColor(Theme.ACCENT_PURPLE)
        memChip.background = Theme.roundedDrawable(Theme.ACCENT_PURPLE_SOFT, dp(8f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)

        pasteBtn.applyTheme(Theme.TEXT_SECONDARY)
        historyBtn.applyTheme(Theme.TEXT_SECONDARY)
        settingsBtn.applyTheme(Theme.TEXT_SECONDARY)

        loadingPill.background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(16f), dpInt(1f), Theme.ACCENT_PURPLE_BORDER)
        loadingLabel.setTextColor(Theme.TEXT_PRIMARY)
        loadingCancelBtn.setTextColor(Theme.ACTION_TEXT)
        loadingCancelBtn.background = Theme.roundedDrawable(Theme.ACTION_KEY, dp(10f), dpInt(1f), Theme.ACTION_KEY_RIM)

        pasteBubble.setTextColor(Theme.TEXT_PRIMARY)
        pasteBubble.background = Theme.roundedDrawable(Theme.CARD_ELEVATED, dp(18f), dpInt(1.2f), Theme.ACCENT_PURPLE)

        toastView.setTextColor(Theme.TEXT_PRIMARY)
        toastView.background = Theme.roundedDrawable(Theme.TOAST_BG, dp(20f), dpInt(1f), Theme.TOAST_BORDER)

        mathDisplayView.applyTheme()
        mathResultView.applyTheme()
        equationSolutionsView.applyTheme()
        systemsModeView.applyTheme()
        keypadView.applyTheme()

        funcPopupBar.applyTheme()
        graphTableSheet.applyTheme()
        variablesSheet.applyTheme()
        constantsSheet.applyTheme()
        historySheet.applyTheme()
        settingsSheet.applyTheme()
        copyFormatOverlay.applyTheme()
        storeVarOverlay.applyTheme()
        tutorialOverlay.applyTheme()
    }

    private fun applyModePillStyle(cmplx: Boolean, force: Boolean = false) {
        if (!force && lastModePillCmplx == cmplx) return
        lastModePillCmplx = cmplx
        if (cmplx) {
            modePill.text = "CMPLX"
            modePill.setTextColor(Theme.CMPLX_CYAN)
            modePill.background = Theme.roundedDrawable(Theme.CMPLX_BG, dp(8f), dpInt(1f), Theme.CMPLX_BORDER)
        } else {
            modePill.text = "COMP"
            modePill.setTextColor(Theme.TEXT_SECONDARY)
            modePill.background = Theme.roundedDrawable(Theme.PILL_IDLE_BG, dp(8f), dpInt(1f), Theme.PILL_IDLE_BORDER)
        }
    }

    private fun dispatchStateAction(action: () -> EngineState) {
        if (engine.isBusy) {
            dispatchHeavyStateAction(action)
        } else {
            hideLoadingPill()
            engine.invalidatePendingStateOps()
            applyState(action())
        }
    }

    private fun dispatchHeavyStateAction(
        action: () -> EngineState,
        onComplete: ((EngineState) -> Unit)? = null
    ) {
        rootFrame.removeCallbacks(loadingSpinnerRunnable)
        var gen = -1L
        gen = engine.dispatchAsync(
            cancelPrevious = true,
            work = action,
            onResult = { state ->
                if (activeAsyncGen == gen) {
                    hideLoadingPill()
                }
                applyState(state)
                onComplete?.invoke(state)
            }
        )
        activeAsyncGen = gen
        rootFrame.postDelayed(loadingSpinnerRunnable, 150L)
    }

    private fun cancelActiveAsyncOp() {
        hideLoadingPill()
        engine.invalidatePendingStateOps()
        showToast("Cálculo cancelado")
    }

    private fun hideLoadingPill() {
        activeAsyncGen = -1L
        rootFrame.removeCallbacks(loadingSpinnerRunnable)
        loadingPill.animate().cancel()
        loadingPill.visibility = View.GONE
    }

    private fun openGraphTableSheet() {
        dismissPasteBubble()
        if (currentState.system.active) {
            showToast("Sal del modo Sistemas para graficar f(x)")
            return
        }
        graphTableSheet.openWithSeparator(currentState.indicators.decimalSeparator)
    }

    private fun buildTutorialSteps(): List<TutorialOverlayView.StepTarget> = listOf(
        TutorialOverlayView.StepTarget(
            title = "2ª función con un gesto",
            body = "Las teclas con texto dorado tienen 2ª función: desliza arriba o mantén pulsado (por ejemplo ↶ en AC o M+ / M− en + y −).",
            tryPrompt = "↑ Pruébalo: desliza hacia arriba en √□",
            successText = "✓ ¡Perfecto! Has activado la raíz cúbica ∛□",
            interactive = true,
            gestureCue = TutorialOverlayView.GestureCue.SWIPE_UP,
            cornerRadiusDp = 14f,
            padDp = 6f,
            onEnter = {
                engine.invalidatePendingStateOps()
                engine.setSettings(calcMode = "COMP")
                applyState(engine.handleKey("key_ac"), persist = false)
            },
            rectProvider = {
                keypadView.getKeyView("key_sqrt")?.let { TutorialOverlayView.rectOf(it, tutorialOverlay) }
            }
        ),
        TutorialOverlayView.StepTarget(
            title = "Resultados exactos y S⇔D",
            body = "CalculaR da fracciones, raíces y múltiplos de π exactos. Toca S⇔D para alternar con decimal (en CMPLX, desliza ↑ en r∠θ).",
            tryPrompt = "Toca S⇔D para cambiar entre √2 y decimal",
            successText = "✓ ¡Genial! Cambia de formato sin perder precisión",
            interactive = true,
            gestureCue = TutorialOverlayView.GestureCue.TAP,
            cornerRadiusDp = 14f,
            padDp = 4f,
            onEnter = {
                engine.invalidatePendingStateOps()
                engine.setSettings(calcMode = "COMP", preferDecimals = false)
                engine.handleKey("key_ac")
                engine.handleKey("key_sqrt")
                engine.handleKey("key_2")
                applyState(engine.handleKey("key_equals"), persist = false)
            },
            rectProvider = { TutorialOverlayView.rectOf(resultHost, tutorialOverlay) },
            cueRectProvider = { mathResultView.getSdChipRectRelativeTo(tutorialOverlay) },
            touchRectProvider = { mathResultView.getSdChipRectRelativeTo(tutorialOverlay) }
        ),
        TutorialOverlayView.StepTarget(
            title = "Variables rápidas y STO →",
            body = "Escribe A–F e y deslizando ↑ en 7–9, 4–6 y 1. Para guardar al instante, activa STO → en Variables y toca una tecla dorada.",
            tryPrompt = "↑ Pruébalo: desliza arriba (o mantén) en Variables",
            successText = "✓ ¡STO → activo! Las teclas doradas guardan con un toque",
            interactive = true,
            gestureCue = TutorialOverlayView.GestureCue.SWIPE_UP,
            cornerRadiusDp = 12f,
            padDp = 6f,
            autoAdvanceMs = 1700L,
            onEnter = { keypadView.setStoMode(false) },
            onExit = { keypadView.setStoMode(false) },
            rectProvider = { TutorialOverlayView.rectOf(keypadView.getVariablesPillView(), tutorialOverlay) },
            completedRectProvider = {
                TutorialOverlayView.unionOf(
                    keypadView.getStoTargetViews() + keypadView.getVariablesPillView(),
                    tutorialOverlay
                )
            }
        ),
        TutorialOverlayView.StepTarget(
            title = "f(x), FACT, gráficas y ecuaciones",
            body = "En f(x) tienes hiperbólicas, combinatoria, factores primos (FACT) y gráfica con modo Trazar. Para ecuaciones, desliza ↑ en =.",
            tryPrompt = "Toca f(x) para abrir el panel de funciones",
            successText = "✓ ¡Listo! Aquí tienes FACT, hiperbólicas y Gráfica",
            interactive = true,
            gestureCue = TutorialOverlayView.GestureCue.TAP,
            cornerRadiusDp = 12f,
            padDp = 6f,
            autoAdvanceMs = 1700L,
            onEnter = { funcPopupBar.close() },
            onExit = { funcPopupBar.close() },
            rectProvider = { TutorialOverlayView.rectOf(keypadView.getFuncPillView(), tutorialOverlay) },
            completedRectProvider = {
                TutorialOverlayView.unionOf(
                    listOf(funcPopupBar, keypadView.getFuncPillView()),
                    tutorialOverlay
                )
            }
        ),
        TutorialOverlayView.StepTarget(
            title = "Barra rápida, Historial y Ajustes",
            body = "Cambia DEG/RAD o COMP/CMPLX con un toque. En el historial usa Insertar/+ sin borrar tu fórmula, y ajusta temas y vibración en Ajustes.",
            tryPrompt = "Toca COMP (o DEG) para probar el cambio rápido",
            successText = "✓ ¡Todo listo! Pulsa «¡Empezar!» para usar CalculaR",
            interactive = true,
            gestureCue = TutorialOverlayView.GestureCue.TAP,
            cornerRadiusDp = 14f,
            padDp = 4f,
            autoAdvanceMs = 0L,
            rectProvider = { TutorialOverlayView.rectOf(topBarView, tutorialOverlay) },
            cueRectProvider = { TutorialOverlayView.rectOf(modePill, tutorialOverlay) },
            touchRectProvider = { TutorialOverlayView.unionOf(listOf(anglePill, modePill), tutorialOverlay) }
        )
    )

    private fun startTutorial() {
        funcPopupBar.close()
        dismissPasteBubble()
        keypadView.setStoMode(false)
        storeVarOverlay.close()
        copyFormatOverlay.close()

        engine.invalidatePendingStateOps()
        engine.pushSandbox()

        if (currentState.system.active) {
            applyState(engine.exitSystemMode(), persist = false)
        }
        tutorialOverlay.start()
    }

    private fun restoreTutorialSnapshot() {
        funcPopupBar.close()
        keypadView.setStoMode(false)
        engine.invalidatePendingStateOps()
        val restored = engine.popSandbox()
        applyState(restored, persist = false)
    }

    private fun performPasteFromClipboard() {
        val clipText = try {
            val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
            cm?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this)?.toString()
        } catch (_: Exception) {
            showToast("No se pudo leer el portapapeles")
            return
        }
        if (clipText.isNullOrBlank()) {
            showToast("Portapapeles vacío")
            return
        }
        if (clipText.length > 8000) {
            showToast("Texto demasiado largo para pegar")
            return
        }
        dispatchHeavyStateAction(
            action = { engine.pasteText(clipText) },
            onComplete = { state ->
                state.pasteResult?.message?.takeIf { it.isNotEmpty() }?.let { msg ->
                    showToast(msg)
                }
            }
        )
    }

    private fun showPasteBubbleAt(rawX: Float, rawY: Float) {
        val rootLoc = IntArray(2)
        rootFrame.getLocationInWindow(rootLoc)
        val localX = rawX - rootLoc[0]
        val localY = rawY - rootLoc[1]

        pasteBubble.measure(
            View.MeasureSpec.makeMeasureSpec(rootFrame.width.coerceAtLeast(100), View.MeasureSpec.AT_MOST),
            View.MeasureSpec.makeMeasureSpec(rootFrame.height.coerceAtLeast(100), View.MeasureSpec.AT_MOST)
        )
        val bw = pasteBubble.measuredWidth
        val bh = pasteBubble.measuredHeight

        val maxLeft = (rootFrame.width - bw - dpInt(12f)).coerceAtLeast(dpInt(12f))
        val left = (localX.toInt() - bw / 2).coerceIn(dpInt(12f), maxLeft)
        val top = (localY.toInt() - bh - dpInt(14f)).coerceAtLeast(dpInt(24f))

        (pasteBubble.layoutParams as? FrameLayout.LayoutParams)?.let { lp ->
            lp.leftMargin = left
            lp.topMargin = top
            pasteBubble.layoutParams = lp
        }
        pasteDismissLayer.visibility = View.VISIBLE
        pasteBubble.visibility = View.VISIBLE
        pasteBubble.alpha = 0f
        pasteBubble.scaleX = 0.9f
        pasteBubble.scaleY = 0.9f
        pasteBubble.animate().alpha(1f).scaleX(1f).scaleY(1f).setDuration(130L).start()
    }

    private fun dismissPasteBubble() {
        if (pasteBubble.visibility != View.VISIBLE) return
        pasteDismissLayer.visibility = View.GONE
        pasteBubble.animate().cancel()
        pasteBubble.visibility = View.GONE
    }

    private fun toggleFuncBar() {
        if (funcPopupBar.isOpen) {
            funcPopupBar.close()
            return
        }
        funcPopupBar.updateIndicators(currentState.indicators)
        val keypadLoc = IntArray(2)
        val rootLoc = IntArray(2)
        keypadView.getLocationInWindow(keypadLoc)
        rootFrame.getLocationInWindow(rootLoc)

        val lp = (funcPopupBar.layoutParams as? FrameLayout.LayoutParams) ?: FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.WRAP_CONTENT
        )

        if (isLandscapeLayout) {
            val pillView = keypadView.getFuncPillView()
            val pillLoc = IntArray(2)
            pillView.getLocationInWindow(pillLoc)
            val topInRoot = (pillLoc[1] - rootLoc[1] + pillView.height + dpInt(6f)).coerceAtLeast(dpInt(16f))
            val keypadLeftInRoot = (keypadLoc[0] - rootLoc[0]).coerceAtLeast(dpInt(10f))
            lp.gravity = Gravity.TOP or Gravity.START
            lp.width = (keypadView.width - dpInt(20f)).coerceAtLeast(dpInt(260f))
            lp.leftMargin = keypadLeftInRoot + dpInt(10f)
            lp.rightMargin = dpInt(10f)
            lp.topMargin = topInRoot
            lp.bottomMargin = 0
        } else {
            val keypadTopInRoot = keypadLoc[1] - rootLoc[1]
            val bottomMarginPx = (rootFrame.height - keypadTopInRoot + dpInt(4f)).coerceAtLeast(dpInt(16f))
            lp.gravity = Gravity.BOTTOM
            lp.width = FrameLayout.LayoutParams.MATCH_PARENT
            lp.leftMargin = dpInt(10f)
            lp.rightMargin = dpInt(10f)
            lp.topMargin = 0
            lp.bottomMargin = bottomMarginPx
        }
        funcPopupBar.layoutParams = lp
        funcPopupBar.open()
    }

    private fun buildDisplayTopBar(): View {
        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dpInt(8f), dpInt(6f), dpInt(6f), dpInt(4f))
        }

        val pillsRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }

        // Always-visible tappable DEG/RAD/GRA pill
        anglePill = makeTopBarPill("DEG") {
            funcPopupBar.close()
            dispatchStateAction { engine.cycleAngleMode() }
            if (tutorialOverlay.isOnStep(4)) {
                tutorialOverlay.notifyStepCompleted(4)
            }
        }
        // Always-visible tappable COMP/CMPLX pill
        modePill = makeTopBarPill("COMP") {
            funcPopupBar.close()
            dispatchStateAction { engine.toggleCalcMode() }
            if (tutorialOverlay.isOnStep(4)) {
                tutorialOverlay.notifyStepCompleted(4)
            }
        }
        // Tappable FIX chip -> opens Ajustes directly
        fixChip = makeStatusChip("FIX", Theme.ACCENT_PURPLE, Theme.ACCENT_PURPLE_SOFT, Theme.ACCENT_PURPLE_BORDER) {
            funcPopupBar.close()
            settingsSheet.updatePreferences(
                activeTheme,
                Theme.hapticsEnabled,
                Theme.hapticStrength,
                Theme.thousandsGroupingEnabled
            )
            settingsSheet.updateIndicators(currentState.indicators)
            settingsSheet.open()
        }
        // Tappable M chip -> inserts M directly; long-press opens Variables sheet
        memChip = makeStatusChip("M", Theme.ACCENT_PURPLE, Theme.ACCENT_PURPLE_SOFT, Theme.ACCENT_PURPLE_BORDER) {
            funcPopupBar.close()
            dispatchStateAction { engine.insertVar("M") }
        }.apply {
            setOnLongClickListener {
                Theme.performHaptic(it, HapticFeedbackConstants.LONG_PRESS)
                funcPopupBar.close()
                variablesSheet.updateVariables(currentState.variables)
                variablesSheet.open()
                true
            }
        }

        pillsRow.addView(anglePill, pillParams())
        pillsRow.addView(modePill, pillParams())
        pillsRow.addView(fixChip, pillParams())
        pillsRow.addView(memChip, pillParams())

        val pillsScroll = HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
            overScrollMode = View.OVER_SCROLL_NEVER
            addView(pillsRow, FrameLayout.LayoutParams(FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT))
        }

        pasteBtn = VectorIconButton(this, VectorIconButton.IconKind.PASTE, Theme.TEXT_SECONDARY).apply {
            contentDescription = "Pegar"
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                funcPopupBar.close()
                dismissPasteBubble()
                performPasteFromClipboard()
            }
        }
        historyBtn = VectorIconButton(this, VectorIconButton.IconKind.HISTORY, Theme.TEXT_SECONDARY).apply {
            contentDescription = "Historial"
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                funcPopupBar.close()
                dismissPasteBubble()
                historySheet.updateHistory(currentState.history, currentState.indicators.preferDecimals)
                historySheet.open()
            }
        }
        settingsBtn = VectorIconButton(this, VectorIconButton.IconKind.SETTINGS, Theme.TEXT_SECONDARY).apply {
            contentDescription = "Ajustes"
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                funcPopupBar.close()
                dismissPasteBubble()
                settingsSheet.updatePreferences(
                    activeTheme,
                    Theme.hapticsEnabled,
                    Theme.hapticStrength,
                    Theme.thousandsGroupingEnabled
                )
                settingsSheet.updateIndicators(currentState.indicators)
                settingsSheet.open()
            }
        }

        topBar.addView(pillsScroll, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dpInt(6f)
        })
        topBar.addView(pasteBtn, LinearLayout.LayoutParams(dpInt(32f), dpInt(30f)).apply {
            rightMargin = dpInt(5f)
        })
        topBar.addView(historyBtn, LinearLayout.LayoutParams(dpInt(32f), dpInt(30f)).apply {
            rightMargin = dpInt(5f)
        })
        topBar.addView(settingsBtn, LinearLayout.LayoutParams(dpInt(32f), dpInt(30f)))

        return topBar
    }

    private fun makeTopBarPill(label: String, onClick: () -> Unit): TextView =
        TextView(this).apply {
            text = label
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f)
            setTextColor(Theme.ACCENT_PURPLE)
            setPadding(dpInt(8f), dpInt(4f), dpInt(8f), dpInt(4f))
            background = Theme.roundedDrawable(Theme.PILL_IDLE_BG, dp(8f), dpInt(1f), Theme.PILL_IDLE_BORDER)
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                onClick()
            }
        }

    private fun makeStatusChip(
        label: String,
        textColor: Int,
        bgColor: Int,
        borderColor: Int,
        onClick: (() -> Unit)? = null
    ): TextView =
        TextView(this).apply {
            text = label
            typeface = AppFonts.sansBold
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10f)
            setTextColor(textColor)
            setPadding(dpInt(7f), dpInt(4f), dpInt(7f), dpInt(4f))
            background = Theme.roundedDrawable(bgColor, dp(8f), dpInt(1f), borderColor)
            visibility = View.GONE
            if (onClick != null) {
                isClickable = true
                isFocusable = true
                setOnClickListener {
                    Theme.performHaptic(this, HapticFeedbackConstants.KEYBOARD_TAP)
                    onClick()
                }
            }
        }

    private fun pillParams(): LinearLayout.LayoutParams =
        LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
            rightMargin = dpInt(5f)
        }

    private fun initEngineAndRestoreState(savedInstanceState: Bundle?) {
        engine.init()

        val defaultSep = if (DecimalFormatSymbols.getInstance(Locale.getDefault()).decimalSeparator == ',') "," else "."
        val savedSep = prefs.getString(KEY_DECIMAL_SEP, null) ?: defaultSep
        val savedPreferDec = prefs.getBoolean(KEY_PREFER_DEC, false)
        val savedAllowDenomRad = prefs.getBoolean(KEY_ALLOW_DENOM_RADICALS, false)
        val savedAngle = prefs.getString(KEY_ANGLE_MODE, "Deg") ?: "Deg"
        val savedCalcMode = prefs.getString(KEY_CALC_MODE, "COMP") ?: "COMP"
        val savedRounding = prefs.getString(KEY_ROUNDING_MODE, "Norm_2") ?: "Norm_2"
        val savedHistory = prefs.getString(KEY_HISTORY, "") ?: ""
        val savedSession = savedInstanceState?.getString(STATE_SESSION_BUNDLE)
            ?: prefs.getString(KEY_SESSION_STATE, "")
            ?: ""

        val state = engine.bootstrap(
            decimalSeparator = savedSep,
            preferDecimals = savedPreferDec,
            allowDenomRadicals = savedAllowDenomRad,
            calcMode = savedCalcMode,
            angleMode = savedAngle,
            roundingMode = savedRounding,
            historyData = savedHistory,
            sessionState = savedSession
        )

        lastPersistedHistory = savedHistory
        lastPersistedSession = savedSession
        lastPersistedIndicators = state.indicators
        applyState(state, persist = false)
    }

    private fun refreshPhysicalConstants(decimalSep: String) {
        if (lastConstantsSeparator == decimalSep) return
        lastConstantsSeparator = decimalSep
        constantsSheet.setConstants(engine.getConstants())
    }

    private fun applyState(state: EngineState, persist: Boolean = true) {
        currentState = state
        val ind = state.indicators

        // Refresh Rust CODATA constants only when Constants sheet is open and separator changed
        if (constantsSheet.isOpen && ind.decimalSeparator != lastConstantsSeparator) {
            refreshPhysicalConstants(ind.decimalSeparator)
        }

        // Update Top Bar pills (avoid per-keystroke background allocations)
        anglePill.text = ind.angleMode.uppercase(Locale.US)
        applyModePillStyle(ind.cmplx)

        memChip.visibility = if (ind.mem) View.VISIBLE else View.GONE
        if (ind.isFix) {
            val digits = ind.roundingMode.removePrefix("Fix_")
            fixChip.text = "FIX$digits"
            fixChip.visibility = View.VISIBLE
        } else {
            fixChip.visibility = View.GONE
        }

        // Switch cleanly between Integrated Systems Mode and Normal Calculator Mode
        val inSys = state.system.active
        if (inSys != showingSystemLayout) {
            calcStack.visibility = if (inSys) View.GONE else View.VISIBLE
            systemsModeView.visibility = if (inSys) View.VISIBLE else View.GONE
            applyOrientationLayout(landscape = isLandscapeLayout, inSystems = inSys)
        }

        if (inSys) {
            systemsModeView.updateState(state.system)
        } else {
            mathDisplayView.updateState(state)

            val hasEqOut = state.hasEquationOutput
            if (hasEqOut != showingSolutionsLayout) {
                showingSolutionsLayout = hasEqOut
                (mathDisplayView.layoutParams as? LinearLayout.LayoutParams)?.let { lp ->
                    lp.weight = if (hasEqOut) 0.78f else 1.38f
                    mathDisplayView.layoutParams = lp
                }
                (resultHost.layoutParams as? LinearLayout.LayoutParams)?.let { lp ->
                    lp.weight = if (hasEqOut) 1.44f else 0.84f
                    resultHost.layoutParams = lp
                }
            }

            if (hasEqOut) {
                mathResultView.visibility = View.GONE
                equationSolutionsView.visibility = View.VISIBLE
                equationSolutionsView.updateState(state)
                resultDivider.visibility = View.VISIBLE
            } else {
                equationSolutionsView.visibility = View.GONE
                mathResultView.visibility = View.VISIBLE
                mathResultView.updateState(state)
                val showDivider = !state.isError && state.hasResult && state.outputSlot.nodes.isNotEmpty()
                resultDivider.visibility = if (showDivider) View.VISIBLE else View.INVISIBLE
            }
        }

        // Update Touch-First Keypad & FuncPopupBar
        keypadView.updateState(state)
        funcPopupBar.updateIndicators(ind)

        // Keep open sheets live-synced
        if (historySheet.isOpen) {
            historySheet.updateHistory(state.history, ind.preferDecimals)
        }
        if (settingsSheet.isOpen) {
            settingsSheet.updateIndicators(ind)
        }
        if (variablesSheet.isOpen) {
            variablesSheet.updateVariables(state.variables)
        }

        if (persist && !tutorialOverlay.isOpen) {
            persistIfChanged(state)
            if (state.actionMessage.isNotEmpty()) {
                showToast(state.actionMessage)
            }
        }
    }

    private fun persistIfChanged(state: EngineState) {
        val ind = state.indicators
        val editor = prefs.edit()
        var dirty = false

        if (state.serializedHistory != lastPersistedHistory) {
            lastPersistedHistory = state.serializedHistory
            editor.putString(KEY_HISTORY, state.serializedHistory)
            dirty = true
        }

        val prev = lastPersistedIndicators
        if (prev == null ||
            prev.decimalSeparator != ind.decimalSeparator ||
            prev.preferDecimals != ind.preferDecimals ||
            prev.allowDenomRadicals != ind.allowDenomRadicals ||
            prev.angleMode != ind.angleMode ||
            prev.cmplx != ind.cmplx ||
            prev.roundingMode != ind.roundingMode
        ) {
            lastPersistedIndicators = ind
            editor.putString(KEY_DECIMAL_SEP, ind.decimalSeparator)
            editor.putBoolean(KEY_PREFER_DEC, ind.preferDecimals)
            editor.putBoolean(KEY_ALLOW_DENOM_RADICALS, ind.allowDenomRadicals)
            editor.putString(KEY_ANGLE_MODE, ind.angleMode)
            editor.putString(KEY_CALC_MODE, if (ind.cmplx) "CMPLX" else "COMP")
            editor.putString(KEY_ROUNDING_MODE, ind.roundingMode)
            dirty = true
        }

        if (dirty) {
            editor.apply()
        }
    }

    private fun showCopyOverlay(
        plain: String,
        latex: String,
        typst: String,
        target: String,
        historyIndex: Int = -1
    ) {
        dismissPasteBubble()
        if (latex.isEmpty() && typst.isEmpty()) {
            engine.runTraceAsync(
                work = { engine.exportCopy(target, historyIndex) },
                onResult = { res ->
                    if (!isFinishing && !isDestroyed) {
                        val p = plain.ifEmpty { res.plain }
                        val l = res.latex.ifEmpty { p }
                        val t = res.typst.ifEmpty { p }
                        if (p.isNotEmpty() || l.isNotEmpty() || t.isNotEmpty()) {
                            copyFormatOverlay.show(p, l, t)
                        }
                    }
                }
            )
        } else {
            copyFormatOverlay.show(plain, latex.ifEmpty { plain }, typst.ifEmpty { plain })
        }
    }

    private fun copyToClipboard(text: String, labelPrefix: String? = null) {
        if (text.isEmpty()) return
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        cm?.setPrimaryClip(ClipData.newPlainText("CalculaR", text))
        val singleLine = text.replace(Regex("\\s+"), " ").trim()
        val preview = if (singleLine.length > 26) singleLine.take(26) + "…" else singleLine
        val msg = if (labelPrefix != null) "Copiado ($labelPrefix): $preview" else "Copiado: $preview"
        showToast(msg)
    }

    private fun showToast(message: String) {
        toastView.removeCallbacks(hideToastRunnable)
        toastView.animate().cancel()
        toastView.text = message
        toastView.visibility = View.VISIBLE
        toastView.alpha = 0f
        toastView.translationY = dp(12f)
        toastView.animate()
            .alpha(1f)
            .translationY(0f)
            .setDuration(150L)
            .start()
        toastView.postDelayed(hideToastRunnable, 1950L)
    }

    private fun openExternalUrl(url: String) {
        if (!url.startsWith("https://")) return
        try {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
        } catch (_: Exception) {
            showToast("No se pudo abrir el enlace")
        }
    }

    @Suppress("DEPRECATION")
    private fun updateSystemBarAppearance() {
        val isLight = Theme.IS_LIGHT
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.insetsController?.let { controller ->
                val mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                    WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
                controller.setSystemBarsAppearance(if (isLight) mask else 0, mask)
            }
        } else {
            window.statusBarColor = Theme.BG
            window.navigationBarColor = Theme.BG
            var flags = window.decorView.systemUiVisibility
            flags = if (isLight) {
                flags or View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR
            } else {
                flags and View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR.inv()
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                flags = if (isLight) {
                    flags or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
                } else {
                    flags and View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR.inv()
                }
            }
            window.decorView.systemUiVisibility = flags
        }
    }

    @Suppress("DEPRECATION")
    private fun setupSystemBars() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.setDecorFitsSystemWindows(false)
            window.statusBarColor = Color.TRANSPARENT
            window.navigationBarColor = Color.TRANSPARENT

            rootFrame.setOnApplyWindowInsetsListener { _, insets ->
                val bars = insets.getInsets(
                    WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout()
                )
                val ime = insets.getInsets(WindowInsets.Type.ime())
                val sheetImeBottom = maxOf(bars.bottom, ime.bottom)

                mainContent.setPadding(bars.left, bars.top, bars.right, bars.bottom)
                historySheet.applyInsets(bars.left, bars.right, bars.bottom)
                settingsSheet.applyInsets(bars.left, bars.right, bars.bottom)
                variablesSheet.applyInsets(bars.left, bars.right, bars.bottom)
                constantsSheet.applyInsets(bars.left, bars.right, sheetImeBottom)
                graphTableSheet.applyInsets(bars.left, bars.right, sheetImeBottom)
                tutorialOverlay.applyInsets(bars.top, bars.bottom, bars.left, bars.right)

                (toastView.layoutParams as? FrameLayout.LayoutParams)?.let { lp ->
                    lp.bottomMargin = bars.bottom + dpInt(24f)
                    toastView.layoutParams = lp
                }
                WindowInsets.CONSUMED
            }
            rootFrame.requestApplyInsets()
        } else {
            window.statusBarColor = Theme.BG
            window.navigationBarColor = Theme.BG
            val visibleRect = Rect()
            val listener = ViewTreeObserver.OnGlobalLayoutListener {
                rootFrame.getWindowVisibleDisplayFrame(visibleRect)
                val totalH = rootFrame.rootView.height
                val keypadH = totalH - visibleRect.bottom
                val imeHeight = if (totalH > 0 && keypadH > totalH * 0.15f) keypadH else 0
                constantsSheet.applyBottomInset(imeHeight)
                graphTableSheet.applyBottomInset(imeHeight)
            }
            legacyImeListener = listener
            rootFrame.viewTreeObserver.addOnGlobalLayoutListener(listener)
        }
    }

    @Deprecated("Deprecated in Java")
    @Suppress("DEPRECATION")
    override fun onBackPressed() {
        when {
            tutorialOverlay.isOpen -> tutorialOverlay.finish(skipped = true)
            keypadView.isStoMode -> keypadView.setStoMode(false)
            storeVarOverlay.isOpen -> storeVarOverlay.close()
            copyFormatOverlay.isOpen -> copyFormatOverlay.close()
            pasteBubble.visibility == View.VISIBLE -> dismissPasteBubble()
            funcPopupBar.isOpen -> funcPopupBar.close()
            graphTableSheet.isOpen -> graphTableSheet.close()
            constantsSheet.isOpen -> constantsSheet.close()
            variablesSheet.isOpen -> variablesSheet.close()
            settingsSheet.isOpen -> settingsSheet.close()
            historySheet.isOpen -> historySheet.close()
            currentState.system.active -> dispatchStateAction { engine.exitSystemMode() }
            else -> super.onBackPressed()
        }
    }

    override fun onDestroy() {
        rootFrame.removeCallbacks(startTutorialRunnable)
        rootFrame.removeCallbacks(loadingSpinnerRunnable)
        toastView.removeCallbacks(hideToastRunnable)
        legacyImeListener?.let { listener ->
            if (rootFrame.viewTreeObserver.isAlive) {
                rootFrame.viewTreeObserver.removeOnGlobalLayoutListener(listener)
            }
        }
        legacyImeListener = null
        engine.destroy()
        super.onDestroy()
    }
}

/**
 * Display card container with subtle vertical depth gradient and luminous purple top rim.
 */
private class DisplayCardView(context: Context) : LinearLayout(context) {

    private val density = context.resources.displayMetrics.density
    private fun dp(v: Float): Float = v * density

    private val radius = dp(20f)
    private val rectF = RectF()
    private val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(1.0f)
        color = Theme.DISPLAY_RIM
    }
    private val topRimPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp(1.25f)
        strokeCap = Paint.Cap.ROUND
    }

    init {
        setWillNotDraw(false)
    }

    fun applyTheme() {
        borderPaint.color = Theme.DISPLAY_RIM
        rebuildShaders(width, height)
        invalidate()
    }

    private fun rebuildShaders(w: Int, h: Int) {
        if (w > 0 && h > 0) {
            fillPaint.shader = LinearGradient(
                0f, 0f, 0f, h.toFloat(),
                Theme.DISPLAY_CARD, Theme.DISPLAY_CARD_BOTTOM, Shader.TileMode.CLAMP
            )
            val rimGlow = Theme.withAlpha(Theme.ACCENT_PURPLE, if (Theme.IS_LIGHT) 90 else 145)
            topRimPaint.shader = LinearGradient(
                w * 0.08f, 0f, w * 0.92f, 0f,
                intArrayOf(Color.TRANSPARENT, rimGlow, Color.TRANSPARENT),
                floatArrayOf(0f, 0.5f, 1f),
                Shader.TileMode.CLAMP
            )
        }
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        rebuildShaders(w, h)
    }

    override fun onDraw(canvas: Canvas) {
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return
        val inset = dp(0.6f)
        rectF.set(inset, inset, w - inset, h - inset)
        canvas.drawRoundRect(rectF, radius, radius, fillPaint)
        canvas.drawRoundRect(rectF, radius, radius, borderPaint)
        canvas.drawLine(radius, inset + dp(0.5f), w - radius, inset + dp(0.5f), topRimPaint)
        super.onDraw(canvas)
    }
}
