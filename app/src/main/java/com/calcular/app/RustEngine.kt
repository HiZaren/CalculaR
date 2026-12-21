package com.calcular.app

import org.json.JSONArray
import org.json.JSONObject

/**
 * Direct JNI bridge to the Rust mathematical engine (`libcalcular_core.so`).
 * All 5 native method names and signatures match the C-ABI exports in `rust_core`.
 */
class RustEngine {

    private var handle: Long = 0L

    companion object {
        init {
            System.loadLibrary("calcular_core")
        }
    }

    external fun nativeCreate(): Long
    external fun nativeDestroy(handle: Long)
    external fun nativeHandleKey(handle: Long, keyCode: String): String
    external fun nativeSetCursor(handle: Long, slotId: Int, offset: Int): String
    external fun nativeDispatchCommand(handle: Long, cmdJson: String): String

    fun init() {
        if (handle == 0L) {
            handle = nativeCreate()
        }
    }

    fun destroy() {
        val h = handle
        if (h != 0L) {
            handle = 0L
            nativeDestroy(h)
        }
    }

    fun isInitialized(): Boolean = handle != 0L

    fun getState(): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeDispatchCommand(handle, """{"cmd":"get_state"}"""))
    }

    fun handleKey(keyCode: String): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeHandleKey(handle, keyCode))
    }

    fun setCursor(slotId: Int, offset: Int): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeSetCursor(handle, slotId, offset))
    }

    fun setSettings(
        decimalSeparator: String? = null,
        preferDecimals: Boolean? = null,
        calcMode: String? = null,
        angleMode: String? = null,
        roundingMode: String? = null
    ): EngineState {
        ensureInit()
        val obj = JSONObject().put("cmd", "set_settings")
        if (decimalSeparator != null) obj.put("decimalSeparator", decimalSeparator)
        if (preferDecimals != null) obj.put("preferDecimals", preferDecimals)
        if (calcMode != null) obj.put("calcMode", calcMode)
        if (angleMode != null) obj.put("angleMode", angleMode)
        if (roundingMode != null) obj.put("roundingMode", roundingMode)
        return EngineState.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    fun selectHistory(index: Int, enterEdit: Boolean = false): EngineState {
        ensureInit()
        val obj = JSONObject()
            .put("cmd", "select_history")
            .put("index", index)
            .put("enterEdit", enterEdit)
        return EngineState.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    fun clearHistory(): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeDispatchCommand(handle, """{"cmd":"clear_history"}"""))
    }

    fun exportHistory(): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeDispatchCommand(handle, """{"cmd":"export_history"}"""))
    }

    fun importHistory(data: String): EngineState {
        ensureInit()
        val obj = JSONObject()
            .put("cmd", "import_history")
            .put("data", data)
        return EngineState.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    fun cycleAngleMode(): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeDispatchCommand(handle, """{"cmd":"cycle_angle_mode"}"""))
    }

    fun toggleCalcMode(): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeDispatchCommand(handle, """{"cmd":"toggle_calc_mode"}"""))
    }

    fun toggleSd(): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeDispatchCommand(handle, """{"cmd":"toggle_sd"}"""))
    }

    fun solveSystem(size: Int, matrix: List<List<String>>): SystemSolveResult {
        ensureInit()
        val rowsArr = JSONArray()
        for (row in matrix) {
            val rowArr = JSONArray()
            for (cell in row) {
                rowArr.put(cell)
            }
            rowsArr.put(rowArr)
        }
        val obj = JSONObject()
            .put("cmd", "solve_system")
            .put("size", size)
            .put("matrix", rowsArr)
        return SystemSolveResult.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    fun useSolutionAsAns(index: Int): EngineState {
        ensureInit()
        val obj = JSONObject()
            .put("cmd", "use_solution_as_ans")
            .put("index", index)
        return EngineState.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    fun storeVar(name: String): EngineState {
        ensureInit()
        val obj = JSONObject()
            .put("cmd", "store_var")
            .put("name", name)
        return EngineState.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    fun clearVar(name: String): EngineState {
        ensureInit()
        val obj = JSONObject()
            .put("cmd", "clear_var")
            .put("name", name)
        return EngineState.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    fun memOp(op: String): EngineState {
        ensureInit()
        val obj = JSONObject()
            .put("cmd", "mem_op")
            .put("op", op)
        return EngineState.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    fun insertVar(name: String): EngineState {
        ensureInit()
        val obj = JSONObject()
            .put("cmd", "insert_var")
            .put("name", name)
        return EngineState.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    fun insertConst(index: Int): EngineState {
        ensureInit()
        val obj = JSONObject()
            .put("cmd", "insert_const")
            .put("index", index)
        return EngineState.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    fun toggleEng(dir: Int): EngineState {
        ensureInit()
        val obj = JSONObject()
            .put("cmd", "toggle_eng")
            .put("dir", dir)
        return EngineState.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    fun toggleDegOutput(): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeDispatchCommand(handle, """{"cmd":"toggle_deg_output"}"""))
    }

    fun enterSystemMode(): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeDispatchCommand(handle, """{"cmd":"enter_system_mode"}"""))
    }

    fun exitSystemMode(): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeDispatchCommand(handle, """{"cmd":"exit_system_mode"}"""))
    }

    fun systemSelectEq(index: Int): EngineState {
        ensureInit()
        val obj = JSONObject()
            .put("cmd", "system_select_eq")
            .put("index", index)
        return EngineState.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    fun systemAddEq(): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeDispatchCommand(handle, """{"cmd":"system_add_eq"}"""))
    }

    fun systemRemoveEq(index: Int): EngineState {
        ensureInit()
        val obj = JSONObject()
            .put("cmd", "system_remove_eq")
            .put("index", index)
        return EngineState.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    fun systemClear(): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeDispatchCommand(handle, """{"cmd":"system_clear"}"""))
    }

    fun systemSolve(): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeDispatchCommand(handle, """{"cmd":"system_solve"}"""))
    }

    fun systemToggleSd(): EngineState {
        ensureInit()
        return EngineState.fromJson(nativeDispatchCommand(handle, """{"cmd":"system_toggle_sd"}"""))
    }

    fun pasteText(text: String): EngineState {
        ensureInit()
        val obj = JSONObject()
            .put("cmd", "paste_text")
            .put("text", text)
        return EngineState.fromJson(nativeDispatchCommand(handle, obj.toString()))
    }

    private fun ensureInit() {
        if (handle == 0L) {
            handle = nativeCreate()
        }
    }
}
