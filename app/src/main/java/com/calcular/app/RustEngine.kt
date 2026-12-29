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
    @Volatile
    private var lastState: EngineState? = null

    private val mainHandler = Handler(Looper.getMainLooper())
    private val executor: ExecutorService = Executors.newSingleThreadExecutor { r ->
        Thread(r, "CalculaR-Engine").apply { isDaemon = true }
    }
    private val stateGeneration = AtomicLong(0L)
    private val tableGeneration = AtomicLong(0L)
    private val traceGeneration = AtomicLong(0L)
    private val currentEpoch = AtomicLong(0L)
    private val activeOpEpoch = ThreadLocal<Long>()
    private val inFlightOps = AtomicInteger(0)

    val isBusy: Boolean
        get() = inFlightOps.get() > 0

    companion object {
        init {
            System.loadLibrary("calcular_core")
        }
    }

    private external fun nativeCreate(): Long
    private external fun nativeDestroy(handle: Long)
    private external fun nativeCancel(handle: Long): Long
    private external fun nativeHandleKey(handle: Long, keyCode: String, expectedEpoch: Long): String
    private external fun nativeSetCursor(handle: Long, slotId: Int, offset: Int, expectedEpoch: Long): String
    private external fun nativeDispatchCommand(handle: Long, cmdJson: String, expectedEpoch: Long): String

    fun init() {
        synchronized(lock) {
            if (destroyed) return
            if (handle == 0L) {
                handle = nativeCreate()
                currentEpoch.set(0L)
            }
        }
    }

    fun cancelCurrentEval() {
        synchronized(cancelLock) {
            val h = handle
            if (h != 0L && !destroyed) {
                val ep = nativeCancel(h)
                if (ep > 0L) {
                    currentEpoch.accumulateAndGet(ep) { prev, next -> maxOf(prev, next) }
                }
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
        traceGeneration.incrementAndGet()
        executor.shutdown()
        mainHandler.removeCallbacksAndMessages(null)
        val oldHandle = synchronized(cancelLock) {
            val h = handle
            handle = 0L
            if (h != 0L) {
                nativeCancel(h)
            }
            h
        }
        if (oldHandle != 0L) {
            nativeDestroy(oldHandle)
        }
        lastState = null
    }

    /**
     * Executes a state-producing operation on the background engine thread.
     * Drops stale results if a newer state operation was requested before completion.
     */
    fun dispatchAsync(
        cancelPrevious: Boolean = true,
        work: () -> EngineState,
        onResult: (EngineState) -> Unit,
        onError: ((String) -> Unit)? = null
    ): Long {
        if (destroyed) return -1L
        if (cancelPrevious) {
            cancelCurrentEval()
        }
        val opEpoch = currentEpoch.get()
        val gen = stateGeneration.incrementAndGet()
        inFlightOps.incrementAndGet()
        return try {
            executor.execute {
                val prevEpoch = activeOpEpoch.get()
                activeOpEpoch.set(opEpoch)
                var errorMsg: String? = null
                val result = try {
                    if (destroyed || stateGeneration.get() != gen) null else work()
                } catch (e: Exception) {
                    errorMsg = e.message ?: "Error interno del motor"
                    null
                } finally {
                    if (prevEpoch != null) activeOpEpoch.set(prevEpoch) else activeOpEpoch.remove()
                    inFlightOps.decrementAndGet()
                }
                if (errorMsg != null && !destroyed && stateGeneration.get() == gen) {
                    mainHandler.post {
                        if (!destroyed && stateGeneration.get() == gen) {
                            onError?.invoke(errorMsg!!)
                        }
                    }
                } else if (result != null && !destroyed && stateGeneration.get() == gen) {
                    mainHandler.post {
                        if (!destroyed && stateGeneration.get() == gen) {
                            onResult(result)
                        }
                    }
                }
            }
            gen
        } catch (_: Exception) {
            inFlightOps.decrementAndGet()
            -1L
        }
    }

    /**
     * Executes a general background engine task (such as `evalTable`) using its own
     * generation counter so it never interferes with normal state updates.
     */
    fun <T> runAsync(
        cancelPrevious: Boolean = false,
        work: () -> T,
        onResult: (T) -> Unit,
        onError: ((String) -> Unit)? = null
    ): Long {
        if (destroyed) return -1L
        if (cancelPrevious) {
            cancelCurrentEval()
        }
        val opEpoch = currentEpoch.get()
        val gen = tableGeneration.incrementAndGet()
        inFlightOps.incrementAndGet()
        return try {
            executor.execute {
                val prevEpoch = activeOpEpoch.get()
                activeOpEpoch.set(opEpoch)
                var errorMsg: String? = null
                val result = try {
                    if (destroyed || tableGeneration.get() != gen) null else work()
                } catch (e: Exception) {
                    errorMsg = e.message ?: "Error interno del motor"
                    null
                } finally {
                    if (prevEpoch != null) activeOpEpoch.set(prevEpoch) else activeOpEpoch.remove()
                    inFlightOps.decrementAndGet()
                }
                if (errorMsg != null && !destroyed && tableGeneration.get() == gen) {
                    mainHandler.post {
                        if (!destroyed && tableGeneration.get() == gen) {
                            onError?.invoke(errorMsg!!)
                        }
                    }
                } else if (result != null && !destroyed && tableGeneration.get() == gen) {
                    mainHandler.post {
                        if (!destroyed && tableGeneration.get() == gen) {
                            onResult(result)
                        }
                    }
                }
            }
            gen
        } catch (_: Exception) {
            inFlightOps.decrementAndGet()
            -1L
        }
    }

    /**
     * Executes a lightweight trace evaluation (`evalPoint`) on its own generation counter
     * so dragging the trace crosshair never cancels a full graph/table render.
     */
    fun <T> runTraceAsync(
        work: () -> T,
        onResult: (T) -> Unit,
        onError: ((String) -> Unit)? = null
    ): Long {
        if (destroyed) return -1L
        val gen = traceGeneration.incrementAndGet()
        inFlightOps.incrementAndGet()
        return try {
            executor.execute {
                var errorMsg: String? = null
                val result = try {
                    if (destroyed || traceGeneration.get() != gen) null else work()
                } catch (e: Exception) {
                    errorMsg = e.message ?: "Error interno del motor"
                    null
                } finally {
                    inFlightOps.decrementAndGet()
                }
                if (errorMsg != null && !destroyed && traceGeneration.get() == gen) {
                    mainHandler.post {
                        if (!destroyed && traceGeneration.get() == gen) {
                            onError?.invoke(errorMsg!!)
                        }
                    }
                } else if (result != null && !destroyed && traceGeneration.get() == gen) {
                    mainHandler.post {
                        if (!destroyed && traceGeneration.get() == gen) {
                            onResult(result)
                        }
                    }
                }
            }
            gen
        } catch (_: Exception) {
            inFlightOps.decrementAndGet()
            -1L
        }
    }

    fun handleKey(keyCode: String): EngineState = runStateOp { h, ep ->
        nativeHandleKey(h, keyCode, ep)
    }

    fun setCursor(slotId: Int, offset: Int): EngineState = runStateOp { h, ep ->
        nativeSetCursor(h, slotId, offset, ep)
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

    fun bootstrap(
        decimalSeparator: String,
        preferDecimals: Boolean,
        allowDenomRadicals: Boolean,
        calcMode: String,
        angleMode: String,
        roundingMode: String,
        historyData: String,
        sessionState: String
    ): EngineState {
        val obj = JSONObject()
            .put("cmd", "bootstrap")
            .put("decimalSeparator", decimalSeparator)
            .put("preferDecimals", preferDecimals)
            .put("allowDenomRadicals", allowDenomRadicals)
            .put("calcMode", calcMode)
            .put("angleMode", angleMode)
            .put("roundingMode", roundingMode)
            .put("historyData", historyData)
            .put("sessionState", sessionState)
        return dispatchStateCmd(obj.toString())
    }

    fun exportCopy(target: String, index: Int = -1): CopyExportResult = synchronized(lock) {
        val h = ensureInitLocked() ?: return CopyExportResult()
        val ep = activeOpEpoch.get() ?: currentEpoch.get()
        val obj = JSONObject()
            .put("cmd", "export_copy")
            .put("target", target)
        if (index >= 0) {
            obj.put("index", index)
        }
        CopyExportResult.fromJson(nativeDispatchCommand(h, obj.toString(), ep))
    }

    fun pushSandbox(): EngineState =
        dispatchStateCmd("""{"cmd":"push_sandbox"}""")

    fun popSandbox(): EngineState =
        dispatchStateCmd("""{"cmd":"pop_sandbox"}""")

    fun getConstants(): List<PhysicalConstantItem> = synchronized(lock) {
        val h = ensureInitLocked() ?: return emptyList()
        val ep = activeOpEpoch.get() ?: currentEpoch.get()
        PhysicalConstantItem.fromJsonResponse(nativeDispatchCommand(h, """{"cmd":"get_constants"}""", ep))
    }

    fun evalPoint(x: Double): PointEvalResult = synchronized(lock) {
        if (!x.isFinite()) {
            return PointEvalResult(ok = false, error = "Coordenada x inválida")
        }
        val h = ensureInitLocked() ?: return PointEvalResult(ok = false, error = "Motor no disponible")
        val ep = activeOpEpoch.get() ?: currentEpoch.get()
        val obj = JSONObject()
            .put("cmd", "eval_point")
            .put("x", x)
        PointEvalResult.fromJson(nativeDispatchCommand(h, obj.toString(), ep))
    }

    fun evalTable(
        start: Double,
        end: Double,
        step: Double,
        plotPoints: Int = 301,
        mode: String = "both",
        startExpr: String? = null,
        endExpr: String? = null,
        stepExpr: String? = null
    ): TableEvalResult = synchronized(lock) {
        val hasStartExpr = !startExpr.isNullOrBlank()
        val hasEndExpr = !endExpr.isNullOrBlank()
        val hasStepExpr = !stepExpr.isNullOrBlank()
        if ((!hasStartExpr && !start.isFinite()) ||
            (!hasEndExpr && !end.isFinite()) ||
            (!hasStepExpr && !step.isFinite())
        ) {
            return TableEvalResult(ok = false, error = "Rango inválido")
        }
        val h = ensureInitLocked() ?: return TableEvalResult(ok = false, error = "Motor no disponible")
        val ep = activeOpEpoch.get() ?: currentEpoch.get()
        val obj = JSONObject()
            .put("cmd", "eval_table")
            .put("mode", mode)
            .put("start", if (start.isFinite()) start else -5.0)
            .put("end", if (end.isFinite()) end else 5.0)
            .put("step", if (step.isFinite()) step else 1.0)
            .put("plotPoints", plotPoints)
        if (hasStartExpr) obj.put("startExpr", startExpr)
        if (hasEndExpr) obj.put("endExpr", endExpr)
        if (hasStepExpr) obj.put("stepExpr", stepExpr)
        TableEvalResult.fromJson(nativeDispatchCommand(h, obj.toString(), ep))
    }

    fun exportSessionState(): String = synchronized(lock) {
        val h = ensureInitLocked() ?: return ""
        val ep = activeOpEpoch.get() ?: currentEpoch.get()
        val raw = nativeDispatchCommand(h, """{"cmd":"export_session_state"}""", ep)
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

    private fun dispatchStateCmd(cmdJson: String): EngineState = runStateOp { h, ep ->
        nativeDispatchCommand(h, cmdJson, ep)
    }

    private inline fun runStateOp(call: (Long, Long) -> String): EngineState = synchronized(lock) {
        val h = ensureInitLocked() ?: return lastState ?: EngineState()
        val ep = activeOpEpoch.get() ?: currentEpoch.get()
        val raw = call(h, ep)
        if (raw.isEmpty()) {
            return lastState ?: EngineState()
        }
        val parsed = EngineState.fromJson(raw, lastState)
        if (!(parsed.isError && parsed.errorMessage == "Error al leer el estado")) {
            lastState = parsed
        }
        parsed
    }

    private fun ensureInitLocked(): Long? {
        if (destroyed) return null
        if (handle == 0L) {
            handle = nativeCreate()
            currentEpoch.set(0L)
        }
        return if (handle == 0L) null else handle
    }
}
