package com.calcular.app

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Shader
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.TextView
import java.text.DecimalFormatSymbols
import java.util.Locale

class MainActivity : Activity() {

    companion object {
        private const val PREFS_NAME = "calcular_v2_prefs"
        private const val KEY_DECIMAL_SEP = "decimal_separator"
        private const val KEY_PREFER_DEC = "prefer_decimals"
        private const val KEY_ANGLE_MODE = "angle_mode"
        private const val KEY_CALC_MODE = "calc_mode"
        private const val KEY_ROUNDING_MODE = "rounding_mode"
        private const val KEY_HISTORY = "serialized_history"
        private const val KEY_TUTORIAL_SEEN = "tutorial_v31_seen"
    }

    private val engine = RustEngine()
    private lateinit var prefs: SharedPreferences

    private lateinit var rootFrame: FrameLayout
    private lateinit var mainContent: LinearLayout
    private lateinit var displayCard: DisplayCardView
    private lateinit var topBarView: View

    // Top bar pills & actions
    private lateinit var anglePill: TextView
    private lateinit var modePill: TextView
    private lateinit var shiftChip: TextView
    private lateinit var memChip: TextView
    private lateinit var fixChip: TextView
    private lateinit var pasteBtn: VectorIconButton
    private lateinit var historyBtn: VectorIconButton
    private lateinit var settingsBtn: VectorIconButton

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

    // Overlays & Sheets
    private lateinit var hypDismissLayer: View
    private lateinit var hypPopupBar: HypPopupBar
    private lateinit var pasteDismissLayer: View
    private lateinit var pasteBubble: TextView
    private lateinit var copyFormatOverlay: CopyFormatOverlayView
    private lateinit var variablesSheet: VariablesSheetView
    private lateinit var constantsSheet: ConstantsSheetView
    private lateinit var historySheet: HistorySheetView
    private lateinit var settingsSheet: SettingsSheetView
    private lateinit var tutorialOverlay: TutorialOverlayView
    private lateinit var toastView: TextView

    private var currentState: EngineState = EngineState()
    private var lastPersistedHistory: String = ""
    private var lastPersistedIndicators: Indicators? = null
    private var tutorialInsertedDemoKey = false
    private var docEmptyBeforeTutorial = true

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

        buildUi()
        setContentView(rootFrame)
        setupSystemBars()

        initEngineAndRestoreState()

        if (!prefs.getBoolean(KEY_TUTORIAL_SEEN, false)) {
            rootFrame.post { startTutorial() }
        }
    }

    private fun buildUi() {
        rootFrame = FrameLayout(this).apply {
            setBackgroundColor(Theme.BG)
        }

        mainContent = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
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

        // 1. Display Card (top ~35% normal, ~43% systems mode)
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

        calcStack = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
        }

        mathDisplayView = MathDisplayView(this).apply {
            onSetCursor = { slotId, offset ->
                hypPopupBar.close()
                dismissPasteBubble()
                applyState(engine.setCursor(slotId, offset))
            }
            onLongPressPaste = { rawX, rawY ->
                hypPopupBar.close()
                showPasteBubbleAt(rawX, rawY)
            }
        }
        resultDivider = View(this).apply {
            setBackgroundColor(0xFF231D3A.toInt())
            visibility = View.INVISIBLE
        }

        resultHost = FrameLayout(this)

        mathResultView = MathResultView(this).apply {
            onCopyResult = { text -> copyToClipboard(text) }
            onLongPressCopy = { plain, latex, typst ->
                dismissPasteBubble()
                copyFormatOverlay.show(plain, latex, typst)
            }
            onToggleSd = { applyState(engine.toggleSd()) }
        }
        equationSolutionsView = EquationSolutionsView(this).apply {
            visibility = View.GONE
            onCopyText = { text -> copyToClipboard(text) }
            onLongPressCopy = { plain, latex, typst ->
                dismissPasteBubble()
                copyFormatOverlay.show(plain, latex, typst)
            }
            onUseAsAns = { idx ->
                applyState(engine.useSolutionAsAns(idx))
                showToast("Guardado en Ans")
            }
            onToggleSd = { applyState(engine.toggleSd()) }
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

        displayCard.addView(
            calcStack,
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f)
        )

        // Integrated touch-first SystemsModeView (zero EditText / zero soft keyboard)
        systemsModeView = SystemsModeView(this).apply {
            visibility = View.GONE
            onSelectEq = { idx ->
                hypPopupBar.close()
                dismissPasteBubble()
                applyState(engine.systemSelectEq(idx))
            }
            onSetCursor = { slotId, offset ->
                hypPopupBar.close()
                dismissPasteBubble()
                applyState(engine.setCursor(slotId, offset))
            }
            onRemoveEq = { idx ->
                applyState(engine.systemRemoveEq(idx))
            }
            onClear = {
                applyState(engine.systemClear())
            }
            onExit = {
                applyState(engine.exitSystemMode())
            }
            onToggleSd = {
                applyState(engine.systemToggleSd())
            }
            onLongPressPaste = { rawX, rawY ->
                hypPopupBar.close()
                showPasteBubbleAt(rawX, rawY)
            }
            onCopyText = { text -> copyToClipboard(text) }
            onLongPressCopy = { plain, latex, typst ->
                dismissPasteBubble()
                copyFormatOverlay.show(plain, latex, typst)
            }
        }
        displayCard.addView(
            systemsModeView,
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f)
        )

        mainContent.addView(
            displayCard,
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 0.35f).apply {
                leftMargin = dpInt(10f)
                rightMargin = dpInt(10f)
                topMargin = dpInt(6f)
                bottomMargin = dpInt(4f)
            }
        )

        // 2. Touch-First Spacious Keypad (bottom ~65% normal, ~57% systems mode)
        keypadView = KeypadView(this).apply {
            onKeyPress = { keyCode ->
                hypPopupBar.close()
                dismissPasteBubble()
                applyState(engine.handleKey(keyCode))
            }
            onOpenSystems = {
                hypPopupBar.close()
                dismissPasteBubble()
                applyState(engine.enterSystemMode())
            }
            onExitSystems = {
                hypPopupBar.close()
                dismissPasteBubble()
                applyState(engine.exitSystemMode())
            }
            onAddSystemEq = {
                hypPopupBar.close()
                dismissPasteBubble()
                applyState(engine.systemAddEq())
            }
            onOpenVariables = {
                hypPopupBar.close()
                dismissPasteBubble()
                variablesSheet.updateVariables(currentState.variables)
                variablesSheet.open()
            }
            onOpenConstants = {
                hypPopupBar.close()
                dismissPasteBubble()
                constantsSheet.open()
            }
            onToggleHyp = {
                dismissPasteBubble()
                toggleHypBar()
            }
            onToggleEng = { dir ->
                hypPopupBar.close()
                dismissPasteBubble()
                applyState(engine.toggleEng(dir))
            }
            onSecondaryGestureTriggered = {
                if (tutorialOverlay.isOpen && tutorialOverlay.isOnSwipeStep()) {
                    tutorialInsertedDemoKey = true
                    tutorialOverlay.notifyStep1GestureCompleted()
                }
            }
        }
        mainContent.addView(
            keypadView,
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 0.65f)
        )

        // 3. Inline Floating HypPopupBar right above the utility strip
        hypDismissLayer = View(this).apply {
            setBackgroundColor(Color.TRANSPARENT)
            visibility = View.GONE
            setOnClickListener { hypPopupBar.close() }
        }
        rootFrame.addView(
            hypDismissLayer,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        hypPopupBar = HypPopupBar(this).apply {
            onSelectKey = { keyCode ->
                applyState(engine.handleKey(keyCode))
            }
            onVisibilityChanged = { open ->
                hypDismissLayer.visibility = if (open) View.VISIBLE else View.GONE
                keypadView.setHypOpen(open)
            }
        }
        rootFrame.addView(
            hypPopupBar,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM
            ).apply {
                leftMargin = dpInt(10f)
                rightMargin = dpInt(10f)
            }
        )

        // 4. Variables & Memory Sheet (A-F, X, Y, M)
        variablesSheet = VariablesSheetView(this).apply {
            onInsertVar = { name ->
                applyState(engine.insertVar(name))
            }
            onStoreVar = { name ->
                applyState(engine.storeVar(name))
                val label = if (name == "X") "x" else if (name == "Y") "y" else name
                showToast("Guardado en $label")
            }
            onClearVar = { name ->
                applyState(engine.clearVar(name))
                val msg = if (name == "X") "x restablecida como incógnita" else "Variable $name borrada"
                showToast(msg)
            }
            onMemOp = { op ->
                applyState(engine.memOp(op))
                showToast(if (op == "add") "Sumado a M (M+)" else "Restado de M (M−)")
            }
        }
        rootFrame.addView(
            variablesSheet,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        // 5. Searchable 40 Physical Constants Sheet
        constantsSheet = ConstantsSheetView(this).apply {
            onSelectConstant = { index ->
                applyState(engine.insertConst(index))
            }
        }
        rootFrame.addView(
            constantsSheet,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        // 6. Visual History Bottom Sheet
        historySheet = HistorySheetView(this).apply {
            onSelectHistory = { idx ->
                applyState(engine.selectHistory(idx, enterEdit = false))
            }
            onCopyText = { text -> copyToClipboard(text) }
            onLongPressCopy = { plain, latex, typst ->
                dismissPasteBubble()
                copyFormatOverlay.show(plain, latex, typst)
            }
            onClearHistory = {
                applyState(engine.clearHistory())
                showToast("Historial borrado")
            }
        }
        rootFrame.addView(
            historySheet,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        // 7. Spanish Settings Bottom Sheet
        settingsSheet = SettingsSheetView(this).apply {
            onDecimalSeparatorChanged = { sep ->
                applyState(engine.setSettings(decimalSeparator = sep))
            }
            onPreferDecimalsChanged = { pref ->
                applyState(engine.setSettings(preferDecimals = pref))
            }
            onAngleModeChanged = { angle ->
                applyState(engine.setSettings(angleMode = angle))
            }
            onCalcModeChanged = { mode ->
                applyState(engine.setSettings(calcMode = mode))
            }
            onRoundingModeChanged = { rounding ->
                applyState(engine.setSettings(roundingMode = rounding))
            }
            onReplayTutorial = {
                rootFrame.postDelayed({ startTutorial() }, 180L)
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

        // 8. Floating Long-Press "Pegar" Pill Bubble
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
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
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

        // 9. Copy Format Picker Overlay (Texto / LaTeX / Typst)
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

        // 10. Floating Purple Toast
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

        // 11. Interactive 5-Step Spotlight Tutorial Overlay (always top-most)
        tutorialOverlay = TutorialOverlayView(this).apply {
            setSteps(buildTutorialSteps())
            onFinished = {
                prefs.edit().putBoolean(KEY_TUTORIAL_SEEN, true).apply()
                if (tutorialInsertedDemoKey && docEmptyBeforeTutorial && !currentState.system.active) {
                    applyState(engine.handleKey("key_ac"))
                }
                tutorialInsertedDemoKey = false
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

    private fun buildTutorialSteps(): List<TutorialOverlayView.StepTarget> = listOf(
        TutorialOverlayView.StepTarget(
            title = "Desliza hacia arriba (2ª función)",
            body = "En las teclas con texto dorado arriba, desliza el dedo hacia arriba para activar su función secundaria. ¡Pruébalo ahora sobre √□!",
            cornerRadiusDp = 14f,
            padDp = 6f,
            rectProvider = {
                keypadView.getKeyView("key_sqrt")?.let { TutorialOverlayView.rectOf(it, tutorialOverlay) }
            }
        ),
        TutorialOverlayView.StepTarget(
            title = "Cursor táctil en fórmulas 2D",
            body = "Toca cualquier parte de una fracción, raíz o exponente para colocar el cursor allí, o arrastra la gota morada para moverte con precisión.",
            cornerRadiusDp = 16f,
            padDp = 4f,
            rectProvider = { TutorialOverlayView.rectOf(mathDisplayView, tutorialOverlay) }
        ),
        TutorialOverlayView.StepTarget(
            title = "Ecuaciones y Sistemas sin ordenar",
            body = "Usa x e = para resolver ecuaciones. Pulsa Sistemas para escribir 2 a 4 ecuaciones sin ordenar (lineales o no lineales) usando el teclado de CalculaR.",
            cornerRadiusDp = 14f,
            padDp = 6f,
            rectProvider = {
                val targets = listOfNotNull(
                    keypadView.getSystemsPillView(),
                    keypadView.getKeyView("key_uservar_X"),
                    keypadView.getKeyView("key_eq_sign")
                )
                TutorialOverlayView.unionOf(targets, tutorialOverlay)
            }
        ),
        TutorialOverlayView.StepTarget(
            title = "Pegar y copiar en LaTeX y Typst",
            body = "Pulsa el icono de pegar (o mantén pulsada la pantalla) para pegar números, ecuaciones o sistemas en Texto, LaTeX o Typst. Mantén pulsado un resultado o «Copiar» en el historial para copiar la fórmula completa y el resultado en LaTeX o Typst.",
            cornerRadiusDp = 12f,
            padDp = 6f,
            rectProvider = { TutorialOverlayView.rectOf(pasteBtn, tutorialOverlay) }
        ),
        TutorialOverlayView.StepTarget(
            title = "Barra rápida y Ajustes",
            body = "Cambia DEG/RAD y COMP/CMPLX con un toque. En Ajustes encontrarás los modos de redondeo con ejemplos claros y podrás repetir este tutorial cuando quieras.",
            cornerRadiusDp = 14f,
            padDp = 4f,
            rectProvider = { TutorialOverlayView.rectOf(topBarView, tutorialOverlay) }
        )
    )

    private fun startTutorial() {
        hypPopupBar.close()
        dismissPasteBubble()
        copyFormatOverlay.close()
        if (currentState.system.active) {
            applyState(engine.exitSystemMode())
        }
        docEmptyBeforeTutorial = currentState.inputSlot.nodes.isEmpty()
        tutorialInsertedDemoKey = false
        tutorialOverlay.start()
    }

    private fun performPasteFromClipboard() {
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        val clipText = cm?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this)?.toString()
        if (clipText.isNullOrBlank()) {
            showToast("Portapapeles vacío")
            return
        }
        val state = engine.pasteText(clipText)
        applyState(state)
        state.pasteResult?.message?.takeIf { it.isNotEmpty() }?.let { msg ->
            showToast(msg)
        }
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

    private fun toggleHypBar() {
        if (hypPopupBar.isOpen) {
            hypPopupBar.close()
            return
        }
        val keypadLoc = IntArray(2)
        val rootLoc = IntArray(2)
        keypadView.getLocationInWindow(keypadLoc)
        rootFrame.getLocationInWindow(rootLoc)
        val keypadTopInRoot = keypadLoc[1] - rootLoc[1]
        val bottomMarginPx = (rootFrame.height - keypadTopInRoot + dpInt(4f)).coerceAtLeast(dpInt(16f))
        (hypPopupBar.layoutParams as? FrameLayout.LayoutParams)?.let { lp ->
            lp.bottomMargin = bottomMarginPx
            hypPopupBar.layoutParams = lp
        }
        hypPopupBar.open()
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
            hypPopupBar.close()
            applyState(engine.cycleAngleMode())
        }
        // Always-visible tappable COMP/CMPLX pill
        modePill = makeTopBarPill("COMP") {
            hypPopupBar.close()
            applyState(engine.toggleCalcMode())
        }

        // Tappable FIX chip -> opens Ajustes directly
        fixChip = makeStatusChip("FIX", Theme.ACCENT_PURPLE, Theme.ACCENT_PURPLE_SOFT, Theme.ACCENT_PURPLE_BORDER) {
            hypPopupBar.close()
            settingsSheet.updateIndicators(currentState.indicators)
            settingsSheet.open()
        }
        // Tappable M chip -> opens Variables sheet directly
        memChip = makeStatusChip("M", Theme.ACCENT_PURPLE, Theme.ACCENT_PURPLE_SOFT, Theme.ACCENT_PURPLE_BORDER) {
            hypPopupBar.close()
            variablesSheet.updateVariables(currentState.variables)
            variablesSheet.open()
        }
        // SHIFT indicator chip
        shiftChip = makeStatusChip("SHIFT", Theme.SHIFT_GOLD, Theme.SHIFT_BG, Theme.SHIFT_BORDER)

        pillsRow.addView(anglePill, pillParams())
        pillsRow.addView(modePill, pillParams())
        pillsRow.addView(fixChip, pillParams())
        pillsRow.addView(memChip, pillParams())
        pillsRow.addView(shiftChip, pillParams())

        val pillsScroll = HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
            overScrollMode = View.OVER_SCROLL_NEVER
            addView(pillsRow, FrameLayout.LayoutParams(FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT))
        }

        pasteBtn = VectorIconButton(this, VectorIconButton.IconKind.PASTE, Theme.TEXT_SECONDARY).apply {
            contentDescription = "Pegar"
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                hypPopupBar.close()
                dismissPasteBubble()
                performPasteFromClipboard()
            }
        }
        historyBtn = VectorIconButton(this, VectorIconButton.IconKind.HISTORY, Theme.TEXT_SECONDARY).apply {
            contentDescription = "Historial"
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                hypPopupBar.close()
                dismissPasteBubble()
                historySheet.updateHistory(currentState.history)
                historySheet.open()
            }
        }
        settingsBtn = VectorIconButton(this, VectorIconButton.IconKind.SETTINGS, Theme.TEXT_SECONDARY).apply {
            contentDescription = "Ajustes"
            setOnClickListener {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                hypPopupBar.close()
                dismissPasteBubble()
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
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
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
                    performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    onClick()
                }
            }
        }

    private fun pillParams(): LinearLayout.LayoutParams =
        LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
            rightMargin = dpInt(5f)
        }

    private fun initEngineAndRestoreState() {
        engine.init()

        val defaultSep = if (DecimalFormatSymbols.getInstance(Locale.getDefault()).decimalSeparator == ',') "," else "."
        val savedSep = prefs.getString(KEY_DECIMAL_SEP, null) ?: defaultSep
        val savedPreferDec = prefs.getBoolean(KEY_PREFER_DEC, false)
        val savedAngle = prefs.getString(KEY_ANGLE_MODE, "Deg") ?: "Deg"
        val savedCalcMode = prefs.getString(KEY_CALC_MODE, "COMP") ?: "COMP"
        val savedRounding = prefs.getString(KEY_ROUNDING_MODE, "Norm_2") ?: "Norm_2"

        var state = engine.setSettings(
            decimalSeparator = savedSep,
            preferDecimals = savedPreferDec,
            calcMode = savedCalcMode,
            angleMode = savedAngle,
            roundingMode = savedRounding
        )

        val savedHistory = prefs.getString(KEY_HISTORY, "") ?: ""
        if (savedHistory.isNotEmpty()) {
            lastPersistedHistory = savedHistory
            state = engine.importHistory(savedHistory)
        }

        lastPersistedIndicators = state.indicators
        applyState(state, persist = false)
    }

    private fun applyState(state: EngineState, persist: Boolean = true) {
        currentState = state
        val ind = state.indicators

        // Update Top Bar pills
        anglePill.text = ind.angleMode.uppercase(Locale.US)
        if (ind.cmplx) {
            modePill.text = "CMPLX"
            modePill.setTextColor(Theme.CMPLX_CYAN)
            modePill.background = Theme.roundedDrawable(Theme.CMPLX_BG, dp(8f), dpInt(1f), Theme.CMPLX_BORDER)
        } else {
            modePill.text = "COMP"
            modePill.setTextColor(Theme.TEXT_SECONDARY)
            modePill.background = Theme.roundedDrawable(Theme.PILL_IDLE_BG, dp(8f), dpInt(1f), Theme.PILL_IDLE_BORDER)
        }

        shiftChip.visibility = if (ind.shift) View.VISIBLE else View.GONE
        memChip.visibility = if (ind.mem) View.VISIBLE else View.GONE
        if (ind.isFix) {
            val digits = ind.roundingMode.removePrefix("Fix_")
            fixChip.text = "FIX$digits"
            fixChip.visibility = View.VISIBLE
        } else {
            fixChip.visibility = View.GONE
        }

        historyBtn.badgeCount = state.history.size

        // Switch cleanly between Integrated Systems Mode and Normal Calculator Mode
        val inSys = state.system.active
        if (inSys != showingSystemLayout) {
            showingSystemLayout = inSys
            calcStack.visibility = if (inSys) View.GONE else View.VISIBLE
            systemsModeView.visibility = if (inSys) View.VISIBLE else View.GONE
            (displayCard.layoutParams as? LinearLayout.LayoutParams)?.let { lp ->
                lp.weight = if (inSys) 0.43f else 0.35f
                displayCard.layoutParams = lp
            }
            (keypadView.layoutParams as? LinearLayout.LayoutParams)?.let { lp ->
                lp.weight = if (inSys) 0.57f else 0.65f
                keypadView.layoutParams = lp
            }
        }

        if (inSys) {
            systemsModeView.updateState(state.system)
        } else {
            // Update Expression Display
            mathDisplayView.updateState(state)

            // Switch cleanly between Equation Solutions panel and normal Result / Live Preview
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

        // Update Touch-First Keypad
        keypadView.updateState(state)

        // Keep open sheets live-synced
        if (historySheet.isOpen) {
            historySheet.updateHistory(state.history)
        }
        if (settingsSheet.isOpen) {
            settingsSheet.updateIndicators(ind)
        }
        if (variablesSheet.isOpen) {
            variablesSheet.updateVariables(state.variables)
        }

        if (persist) {
            persistIfChanged(state)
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
            prev.angleMode != ind.angleMode ||
            prev.cmplx != ind.cmplx ||
            prev.roundingMode != ind.roundingMode
        ) {
            lastPersistedIndicators = ind
            editor.putString(KEY_DECIMAL_SEP, ind.decimalSeparator)
            editor.putBoolean(KEY_PREFER_DEC, ind.preferDecimals)
            editor.putString(KEY_ANGLE_MODE, ind.angleMode)
            editor.putString(KEY_CALC_MODE, if (ind.cmplx) "CMPLX" else "COMP")
            editor.putString(KEY_ROUNDING_MODE, ind.roundingMode)
            dirty = true
        }

        if (dirty) {
            editor.apply()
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
    private fun setupSystemBars() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.setDecorFitsSystemWindows(false)
            window.statusBarColor = Color.TRANSPARENT
            window.navigationBarColor = Color.TRANSPARENT

            window.insetsController?.let { controller ->
                val mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                    WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
                controller.setSystemBarsAppearance(0, mask)
            }

            rootFrame.setOnApplyWindowInsetsListener { _, insets ->
                val bars = insets.getInsets(
                    WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout()
                )
                val ime = insets.getInsets(WindowInsets.Type.ime())
                val sheetImeBottom = maxOf(bars.bottom, ime.bottom)

                mainContent.setPadding(bars.left, bars.top, bars.right, bars.bottom)
                historySheet.applyBottomInset(bars.bottom)
                settingsSheet.applyBottomInset(bars.bottom)
                variablesSheet.applyBottomInset(bars.bottom)
                constantsSheet.applyBottomInset(sheetImeBottom)
                tutorialOverlay.applyInsets(bars.top, bars.bottom)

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
        }
    }

    @Deprecated("Deprecated in Java")
    @Suppress("DEPRECATION")
    override fun onBackPressed() {
        when {
            tutorialOverlay.isOpen -> tutorialOverlay.finish(skipped = true)
            copyFormatOverlay.isOpen -> copyFormatOverlay.close()
            pasteBubble.visibility == View.VISIBLE -> dismissPasteBubble()
            hypPopupBar.isOpen -> hypPopupBar.close()
            constantsSheet.isOpen -> constantsSheet.close()
            variablesSheet.isOpen -> variablesSheet.close()
            settingsSheet.isOpen -> settingsSheet.close()
            historySheet.isOpen -> historySheet.close()
            currentState.system.active -> applyState(engine.exitSystemMode())
            else -> super.onBackPressed()
        }
    }

    override fun onDestroy() {
        toastView.removeCallbacks(hideToastRunnable)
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

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (w > 0 && h > 0) {
            fillPaint.shader = LinearGradient(
                0f, 0f, 0f, h.toFloat(),
                Theme.DISPLAY_CARD, Theme.DISPLAY_CARD_BOTTOM, Shader.TileMode.CLAMP
            )
            topRimPaint.shader = LinearGradient(
                w * 0.08f, 0f, w * 0.92f, 0f,
                intArrayOf(Color.TRANSPARENT, 0x99654FA8.toInt(), Color.TRANSPARENT),
                floatArrayOf(0f, 0.5f, 1f),
                Shader.TileMode.CLAMP
            )
        }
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
