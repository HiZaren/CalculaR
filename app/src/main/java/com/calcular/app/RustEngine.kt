package com.calcular.app

import android.os.Handler
import android.os.Looper
import org.json.JSONObject
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

/**
 * Thread-safe JNI bridge to the Rust mathematical engine (`libcalcular_core.so`).
 * All native method names and signatures match the C-ABI exports in `rust_core`.
 *
 * Heavy evaluations (`key_equals`, `pasteText`, `evalTable`) can run asynchronously on a
 * single-thread background executor with cooperative cancellation (`nativeCancel`) and
 * generation-based stale-result dropping.
 */
class RustEngine {

    @Volatile
    private var handle: Long = 0L

    @Volatile
    private var destroyed: Boolean = false

    private val lock = Any()
    private val cancelLock = Any()
    private var lastState: EngineState? = null

    private val mainHandler = Handler(Looper.getMainLooper())
    private val executor: ExecutorService = Executors.newSingleThreadExecutor { r ->
        Thread(r, "CalculaR-Engine").apply { isDaemon = true }
    }
    private val stateGeneration = AtomicLong(0L)
    private val tableGeneration = AtomicLong(0L)
    private val inFlightOps = AtomicInteger(0)

    val isBusy: Boolean
        get() = inFlightOps.get() > 0

    companion object {
        init {
            System.loadLibrary("calcular_core")
        }
    }

    external fun nativeCreate(): Long
    external fun nativeDestroy(handle: Long)
    external fun nativeCancel(handle: Long)
    external fun nativeHandleKey(handle: Long, keyCode: String): String
    external fun nativeSetCursor(handle: Long, slotId: Int, offset: Int): String
    external fun nativeDispatchCommand(handle: Long, cmdJson: String): String

    fun init() {
        synchronized(lock) {
            if (destroyed) return
            if (handle == 0L) {
                handle = nativeCreate()
            }
        }
    }

    fun cancelCurrentEval() {
        synchronized(cancelLock) {
            val h = handle
            if (h != 0L && !destroyed) {
                nativeCancel(h)
            }
        }
    }

    fun invalidatePendingStateOps(): Long {
        cancelCurrentEval()
        return stateGeneration.incrementAndGet()
    }

    fun destroy() {
        destroyed = true
        stateGeneration.incrementAndGet()
        tableGeneration.incrementAndGet()
        synchronized(cancelLock) {
            val h = handle
            if (h != 0L) {
                nativeCancel(h)
            }
        }
        executor.shutdown()
        mainHandler.removeCallbacksAndMessages(null)
        synchronized(lock) {
            synchronized(cancelLock) {
                val h = handle
                if (h != 0L) {
                    handle = 0L
                    nativeDestroy(h)
                }
            }
            lastState = null
        }
    }

    /**
     * Executes a state-producing operation on the background engine thread.
     * Drops stale results if a newer state operation was requested before completion.
     */
    fun dispatchAsync(
        cancelPrevious: Boolean = true,
        work: () -> EngineState,
        onResult: (EngineState) -> Unit
    ): Long {
        if (destroyed) return -1L
        if (cancelPrevious) {
            cancelCurrentEval()
        }
        val gen = stateGeneration.incrementAndGet()
        inFlightOps.incrementAndGet()
        try {
            executor.execute {
                val result = try {
                    if (destroyed || stateGeneration.get() != gen) null else work()
                } finally {
                    inFlightOps.decrementAndGet()
                }
                if (result != null && !destroyed && stateGeneration.get() == gen) {
                    mainHandler.post {
                        if (!destroyed && stateGeneration.get() == gen) {
                            onResult(result)
                        }
                    }
                }
            }
        } catch (_: Exception) {
            inFlightOps.decrementAndGet()
        }
        return gen
    }

    /**
     * Executes a general background engine task (such as `evalTable`) using its own
     * generation counter so it never interferes with normal state updates.
     */
    fun <T> runAsync(
        cancelPrevious: Boolean = false,
        work: () -> T,
        onResult: (T) -> Unit
    ): Long {
        if (destroyed) return -1L
        if (cancelPrevious) {
            cancelCurrentEval()
        }
        val gen = tableGeneration.incrementAndGet()
        inFlightOps.incrementAndGet()
        try {
            executor.execute {
                val result = try {
                    if (destroyed || tableGeneration.get() != gen) null else work()
                } finally {
                    inFlightOps.decrementAndGet()
                }
                if (result != null && !destroyed && tableGeneration.get() == gen) {
                    mainHandler.post {
                        if (!destroyed && tableGeneration.get() == gen) {
                            onResult(result)
                        }
                    }
                }
            }
        } catch (_: Exception) {
            inFlightOps.decrementAndGet()
        }
        return gen
    }

    fun handleKey(keyCode: String): EngineState = runStateOp { h ->
        nativeHandleKey(h, keyCode)
    }

    fun setCursor(slotId: Int, offset: Int): EngineState = runStateOp { h ->
        nativeSetCursor(h, slotId, offset)
    }

    fun setSettings(
        decimalSeparator: String? = null,
        preferDecimals: Boolean? = null,
        allowDenomRadicals: Boolean? = null,
        calcMode: String? = null,
        angleMode: String? = null,
        roundingMode: String? = null,
        compactUpdates: Boolean? = null
    ): EngineState {
        val obj = JSONObject().put("cmd", "set_settings")
        if (decimalSeparator != null) obj.put("decimalSeparator", decimalSeparator)
        if (preferDecimals != null) obj.put("preferDecimals", preferDecimals)
        if (allowDenomRadicals != null) obj.put("allowDenomRadicals", allowDenomRadicals)
        if (calcMode != null) obj.put("calcMode", calcMode)
        if (angleMode != null) obj.put("angleMode", angleMode)
        if (roundingMode != null) obj.put("roundingMode", roundingMode)
        if (compactUpdates != null) obj.put("compactUpdates", compactUpdates)
        return dispatchStateCmd(obj.toString())
    }

    fun selectHistory(index: Int, enterEdit: Boolean = false): EngineState {
        val obj = JSONObject()
            .put("cmd", "select_history")
            .put("index", index)
            .put("enterEdit", enterEdit)
        return dispatchStateCmd(obj.toString())
    }

    fun clearHistory(): EngineState =
        dispatchStateCmd("""{"cmd":"clear_history"}""")

    fun importHistory(data: String): EngineState {
        val obj = JSONObject()
            .put("cmd", "import_history")
            .put("data", data)
        return dispatchStateCmd(obj.toString())
    }

    fun cycleAngleMode(): EngineState =
        dispatchStateCmd("""{"cmd":"cycle_angle_mode"}""")

    fun toggleCalcMode(): EngineState =
        dispatchStateCmd("""{"cmd":"toggle_calc_mode"}""")

    fun toggleSd(): EngineState =
        dispatchStateCmd("""{"cmd":"toggle_sd"}""")

    fun togglePolar(): EngineState =
        dispatchStateCmd("""{"cmd":"toggle_polar"}""")

    fun toggleFact(): EngineState =
        dispatchStateCmd("""{"cmd":"toggle_fact"}""")

    fun insertHistoryResult(index: Int, setIndex: Int = 0, solIndex: Int = 0): EngineState {
        val obj = JSONObject()
            .put("cmd", "insert_history_result")
            .put("index", index)
            .put("setIndex", setIndex)
            .put("solIndex", solIndex)
        return dispatchStateCmd(obj.toString())
    }

    fun storeSolutionVar(index: Int, name: String): EngineState {
        val obj = JSONObject()
            .put("cmd", "store_solution_var")
            .put("index", index)
            .put("name", name)
        return dispatchStateCmd(obj.toString())
    }

    fun storeSystemSolutionVar(setIndex: Int, varIndex: Int, name: String): EngineState {
        val obj = JSONObject()
            .put("cmd", "store_system_solution_var")
            .put("setIndex", setIndex)
            .put("varIndex", varIndex)
            .put("name", name)
        return dispatchStateCmd(obj.toString())
    }

    fun useSolutionAsAns(index: Int): EngineState {
        val obj = JSONObject()
            .put("cmd", "use_solution_as_ans")
            .put("index", index)
        return dispatchStateCmd(obj.toString())
    }

    fun useSystemSolutionAsAns(setIndex: Int, varIndex: Int): EngineState {
        val obj = JSONObject()
            .put("cmd", "use_system_solution_as_ans")
            .put("setIndex", setIndex)
            .put("varIndex", varIndex)
        return dispatchStateCmd(obj.toString())
    }

    fun storeVar(name: String): EngineState {
        val obj = JSONObject()
            .put("cmd", "store_var")
            .put("name", name)
        return dispatchStateCmd(obj.toString())
    }

    fun clearVar(name: String): EngineState {
        val obj = JSONObject()
            .put("cmd", "clear_var")
            .put("name", name)
        return dispatchStateCmd(obj.toString())
    }

    fun memOp(op: String): EngineState {
        val obj = JSONObject()
            .put("cmd", "mem_op")
            .put("op", op)
        return dispatchStateCmd(obj.toString())
    }

    fun insertVar(name: String): EngineState {
        val obj = JSONObject()
            .put("cmd", "insert_var")
            .put("name", name)
        return dispatchStateCmd(obj.toString())
    }

    fun insertConst(index: Int): EngineState {
        val obj = JSONObject()
            .put("cmd", "insert_const")
            .put("index", index)
        return dispatchStateCmd(obj.toString())
    }

    fun toggleEng(dir: Int): EngineState {
        val obj = JSONObject()
            .put("cmd", "toggle_eng")
            .put("dir", dir)
        return dispatchStateCmd(obj.toString())
    }

    fun enterSystemMode(): EngineState =
        dispatchStateCmd("""{"cmd":"enter_system_mode"}""")

    fun exitSystemMode(): EngineState =
        dispatchStateCmd("""{"cmd":"exit_system_mode"}""")

    fun systemSelectEq(index: Int): EngineState {
        val obj = JSONObject()
            .put("cmd", "system_select_eq")
            .put("index", index)
        return dispatchStateCmd(obj.toString())
    }

    fun systemAddEq(): EngineState =
        dispatchStateCmd("""{"cmd":"system_add_eq"}""")

    fun systemRemoveEq(index: Int): EngineState {
        val obj = JSONObject()
            .put("cmd", "system_remove_eq")
            .put("index", index)
        return dispatchStateCmd(obj.toString())
    }

    fun systemClear(): EngineState =
        dispatchStateCmd("""{"cmd":"system_clear"}""")

    fun systemToggleSd(): EngineState =
        dispatchStateCmd("""{"cmd":"system_toggle_sd"}""")

    fun pasteText(text: String): EngineState {
        val obj = JSONObject()
            .put("cmd", "paste_text")
            .put("text", text)
        return dispatchStateCmd(obj.toString())
    }

    fun getConstants(): List<PhysicalConstantItem> = synchronized(lock) {
        val h = ensureInitLocked() ?: return emptyList()
        PhysicalConstantItem.fromJsonResponse(nativeDispatchCommand(h, """{"cmd":"get_constants"}"""))
    }

    fun evalTable(
        start: Double,
        end: Double,
        step: Double,
        plotPoints: Int = 240
    ): TableEvalResult = synchronized(lock) {
        val h = ensureInitLocked() ?: return TableEvalResult(ok = false, error = "Motor no disponible")
        val obj = JSONObject()
            .put("cmd", "eval_table")
            .put("start", start)
            .put("end", end)
            .put("step", step)
            .put("plotPoints", plotPoints)
        TableEvalResult.fromJson(nativeDispatchCommand(h, obj.toString()))
    }

    fun exportSessionState(): String = synchronized(lock) {
        val h = ensureInitLocked() ?: return ""
        val raw = nativeDispatchCommand(h, """{"cmd":"export_session_state"}""")
        if (raw.isEmpty()) return ""
        try {
            JSONObject(raw).optString("sessionState", "")
        } catch (_: Exception) {
            ""
        }
    }

    fun importSessionState(data: String): EngineState {
        val obj = JSONObject()
            .put("cmd", "import_session_state")
            .put("data", data)
        return dispatchStateCmd(obj.toString())
    }

    private fun dispatchStateCmd(cmdJson: String): EngineState = runStateOp { h ->
        nativeDispatchCommand(h, cmdJson)
    }

    private inline fun runStateOp(call: (Long) -> String): EngineState = synchronized(lock) {
        val h = ensureInitLocked() ?: return lastState ?: EngineState()
        val raw = call(h)
        val parsed = EngineState.fromJson(raw, lastState)
        lastState = parsed
        parsed
    }

    private fun ensureInitLocked(): Long? {
        if (destroyed) return null
        if (handle == 0L) {
            handle = nativeCreate()
        }
        return if (handle == 0L) null else handle
    }
}
