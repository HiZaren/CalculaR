package com.calcular.app

import org.json.JSONArray
import org.json.JSONObject

data class SlotNode(
    val slotId: Int,
    val nodes: List<MathNode>
) {
    companion object {
        val EMPTY = SlotNode(-1, emptyList())

        fun fromJson(obj: JSONObject?): SlotNode {
            if (obj == null) return EMPTY
            val slotId = obj.optInt("slotId", -1)
            val arr = obj.optJSONArray("nodes")
            if (arr == null || arr.length() == 0) {
                return SlotNode(slotId, emptyList())
            }
            val list = ArrayList<MathNode>(arr.length())
            for (i in 0 until arr.length()) {
                val item = arr.optJSONObject(i) ?: continue
                list.add(MathNode.fromJson(item))
            }
            return SlotNode(slotId, list)
        }
    }
}

sealed class MathNode {
    data class Text(val text: String, val italic: Boolean) : MathNode()
    data class Op(val text: String) : MathNode()
    object Eq : MathNode()
    data class Func(val text: String, val sup: String) : MathNode()
    data class Const(val text: String, val sub: String, val italic: Boolean) : MathNode()
    data class Var(val text: String) : MathNode()
    data class Frac(val num: SlotNode, val den: SlotNode) : MathNode()
    data class Sqrt(val body: SlotNode) : MathNode()
    data class NthRoot(val index: SlotNode, val body: SlotNode) : MathNode()
    data class Pow(val base: SlotNode, val exp: SlotNode) : MathNode()
    data class Pow10(val exp: SlotNode) : MathNode()
    data class LogN(val base: SlotNode, val arg: SlotNode) : MathNode()
    data class Deriv(val expr: SlotNode, val at: SlotNode) : MathNode()
    data class Integ(val expr: SlotNode, val lower: SlotNode, val upper: SlotNode) : MathNode()
    data class Sum(val expr: SlotNode, val lower: SlotNode, val upper: SlotNode) : MathNode()
    data class Prod(val expr: SlotNode, val lower: SlotNode, val upper: SlotNode) : MathNode()
    data class Abs(val body: SlotNode) : MathNode()
    object Newline : MathNode()

    companion object {
        fun fromJson(obj: JSONObject): MathNode {
            return when (obj.optString("kind", "text")) {
                "text" -> Text(
                    text = obj.optString("text", ""),
                    italic = obj.optBoolean("italic", false)
                )
                "op" -> Op(text = obj.optString("text", ""))
                "eq" -> Eq
                "func" -> Func(
                    text = obj.optString("text", ""),
                    sup = obj.optString("sup", "")
                )
                "const" -> Const(
                    text = obj.optString("text", ""),
                    sub = obj.optString("sub", ""),
                    italic = obj.optBoolean("italic", false)
                )
                "var" -> Var(text = obj.optString("text", ""))
                "frac" -> Frac(
                    num = SlotNode.fromJson(obj.optJSONObject("num")),
                    den = SlotNode.fromJson(obj.optJSONObject("den"))
                )
                "sqrt" -> Sqrt(
                    body = SlotNode.fromJson(obj.optJSONObject("body"))
                )
                "nthroot" -> NthRoot(
                    index = SlotNode.fromJson(obj.optJSONObject("index")),
                    body = SlotNode.fromJson(obj.optJSONObject("body"))
                )
                "pow" -> Pow(
                    base = SlotNode.fromJson(obj.optJSONObject("base")),
                    exp = SlotNode.fromJson(obj.optJSONObject("exp"))
                )
                "pow10" -> Pow10(
                    exp = SlotNode.fromJson(obj.optJSONObject("exp"))
                )
                "logn" -> LogN(
                    base = SlotNode.fromJson(obj.optJSONObject("base")),
                    arg = SlotNode.fromJson(obj.optJSONObject("arg"))
                )
                "deriv" -> Deriv(
                    expr = SlotNode.fromJson(obj.optJSONObject("expr")),
                    at = SlotNode.fromJson(obj.optJSONObject("at"))
                )
                "integ" -> Integ(
                    expr = SlotNode.fromJson(obj.optJSONObject("expr")),
                    lower = SlotNode.fromJson(obj.optJSONObject("lower")),
                    upper = SlotNode.fromJson(obj.optJSONObject("upper"))
                )
                "sum" -> Sum(
                    expr = SlotNode.fromJson(obj.optJSONObject("expr")),
                    lower = SlotNode.fromJson(obj.optJSONObject("lower")),
                    upper = SlotNode.fromJson(obj.optJSONObject("upper"))
                )
                "prod" -> Prod(
                    expr = SlotNode.fromJson(obj.optJSONObject("expr")),
                    lower = SlotNode.fromJson(obj.optJSONObject("lower")),
                    upper = SlotNode.fromJson(obj.optJSONObject("upper"))
                )
                "abs" -> Abs(
                    body = SlotNode.fromJson(obj.optJSONObject("body"))
                )
                "newline" -> Newline
                else -> Text(text = obj.optString("text", ""), italic = false)
            }
        }
    }
}

data class CursorState(
    val slotId: Int = 0,
    val offset: Int = 0,
    val visible: Boolean = true
) {
    companion object {
        fun fromJson(obj: JSONObject?): CursorState {
            if (obj == null) return CursorState()
            return CursorState(
                slotId = obj.optInt("slotId", 0),
                offset = obj.optInt("offset", 0),
                visible = obj.optBoolean("visible", true)
            )
        }
    }
}

data class Indicators(
    val shift: Boolean = false,
    val mem: Boolean = false,
    val cmplx: Boolean = false,
    val angleMode: String = "Deg",
    val roundingMode: String = "Norm_2",
    val decimalSeparator: String = ".",
    val preferDecimals: Boolean = false,
    val allowDenomRadicals: Boolean = false,
    val polarOutput: Boolean = false,
    val factOutput: Boolean = false
) {
    val isFix: Boolean get() = roundingMode.startsWith("Fix")

    companion object {
        fun fromJson(obj: JSONObject?): Indicators {
            if (obj == null) return Indicators()
            return Indicators(
                shift = obj.optBoolean("shift", false),
                mem = obj.optBoolean("mem", false),
                cmplx = obj.optBoolean("cmplx", false),
                angleMode = obj.optString("angleMode", "Deg"),
                roundingMode = obj.optString("roundingMode", "Norm_2"),
                decimalSeparator = obj.optString("decimalSeparator", "."),
                preferDecimals = obj.optBoolean("preferDecimals", false),
                allowDenomRadicals = obj.optBoolean("allowDenomRadicals", false),
                polarOutput = obj.optBoolean("polarOutput", false),
                factOutput = obj.optBoolean("factOutput", false)
            )
        }
    }
}

data class SolutionItem(
    val label: String,
    val exactSlot: SlotNode,
    val decimalSlot: SlotNode,
    val exactCopyText: String,
    val decimalCopyText: String,
    val exactCopyLatex: String = "",
    val exactCopyTypst: String = "",
    val decimalCopyLatex: String = "",
    val decimalCopyTypst: String = "",
    val isComplex: Boolean = false
) {
    fun plain(exact: Boolean): String = if (exact && exactCopyText.isNotEmpty()) exactCopyText else decimalCopyText
    fun latex(exact: Boolean): String = if (exact && exactCopyLatex.isNotEmpty()) exactCopyLatex else decimalCopyLatex.ifEmpty { plain(exact) }
    fun typst(exact: Boolean): String = if (exact && exactCopyTypst.isNotEmpty()) exactCopyTypst else decimalCopyTypst.ifEmpty { plain(exact) }

    companion object {
        fun fromJsonArray(arr: JSONArray?): List<SolutionItem> {
            if (arr == null || arr.length() == 0) return emptyList()
            val list = ArrayList<SolutionItem>(arr.length())
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                val ec = o.optString("exactCopyText", "")
                val dc = o.optString("decimalCopyText", "")
                list.add(
                    SolutionItem(
                        label = o.optString("label", "x"),
                        exactSlot = SlotNode.fromJson(o.optJSONObject("exactSlot")),
                        decimalSlot = SlotNode.fromJson(o.optJSONObject("decimalSlot")),
                        exactCopyText = ec,
                        decimalCopyText = dc,
                        exactCopyLatex = o.optString("exactCopyLatex", ec),
                        exactCopyTypst = o.optString("exactCopyTypst", ec),
                        decimalCopyLatex = o.optString("decimalCopyLatex", dc),
                        decimalCopyTypst = o.optString("decimalCopyTypst", dc),
                        isComplex = o.optBoolean("isComplex", false)
                    )
                )
            }
            return list
        }
    }
}

data class SystemEquationItem(
    val index: Int,
    val slot: SlotNode
) {
    companion object {
        fun fromJsonArray(arr: JSONArray?): List<SystemEquationItem> {
            if (arr == null || arr.length() == 0) return emptyList()
            val list = ArrayList<SystemEquationItem>(arr.length())
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                list.add(
                    SystemEquationItem(
                        index = o.optInt("index", i),
                        slot = SlotNode.fromJson(o.optJSONObject("slot"))
                    )
                )
            }
            return list
        }
    }
}

data class SystemSolutionSet(
    val values: List<SolutionItem>
) {
    companion object {
        fun fromJsonArray(arr: JSONArray?): List<SystemSolutionSet> {
            if (arr == null || arr.length() == 0) return emptyList()
            val list = ArrayList<SystemSolutionSet>(arr.length())
            for (i in 0 until arr.length()) {
                val inner = arr.optJSONArray(i) ?: continue
                list.add(SystemSolutionSet(SolutionItem.fromJsonArray(inner)))
            }
            return list
        }
    }
}

data class SystemModeResult(
    val status: String = "none",
    val message: String = "",
    val isNonlinear: Boolean = false,
    val copyLatex: String = "",
    val copyTypst: String = "",
    val sets: List<SystemSolutionSet> = emptyList()
) {
    companion object {
        fun fromJson(obj: JSONObject?): SystemModeResult {
            if (obj == null) return SystemModeResult()
            return SystemModeResult(
                status = obj.optString("status", "none"),
                message = obj.optString("message", ""),
                isNonlinear = obj.optBoolean("isNonlinear", false),
                copyLatex = obj.optString("copyLatex", ""),
                copyTypst = obj.optString("copyTypst", ""),
                sets = SystemSolutionSet.fromJsonArray(obj.optJSONArray("sets"))
            )
        }
    }
}

data class SystemModeState(
    val active: Boolean = false,
    val activeEqIndex: Int = 0,
    val useExact: Boolean = true,
    val equations: List<SystemEquationItem> = emptyList(),
    val cursor: CursorState = CursorState(slotId = 1000, offset = 0, visible = false),
    val result: SystemModeResult = SystemModeResult()
) {
    companion object {
        fun fromJson(obj: JSONObject?): SystemModeState {
            if (obj == null) return SystemModeState()
            return SystemModeState(
                active = obj.optBoolean("active", false),
                activeEqIndex = obj.optInt("activeEqIndex", 0),
                useExact = obj.optBoolean("useExact", true),
                equations = SystemEquationItem.fromJsonArray(obj.optJSONArray("equations")),
                cursor = CursorState.fromJson(obj.optJSONObject("cursor")),
                result = SystemModeResult.fromJson(obj.optJSONObject("result"))
            )
        }
    }
}

data class PasteResult(
    val ok: Boolean,
    val format: String,
    val kind: String,
    val message: String
) {
    companion object {
        fun fromJson(obj: JSONObject?): PasteResult? {
            if (obj == null) return null
            return PasteResult(
                ok = obj.optBoolean("ok", false),
                format = obj.optString("format", "unknown"),
                kind = obj.optString("kind", ""),
                message = obj.optString("message", "")
            )
        }
    }
}

data class PhysicalConstantItem(
    val number: Int,
    val symbol: String,
    val text: String,
    val sub: String,
    val italic: Boolean,
    val asciiAlias: String,
    val name: String,
    val valueStr: String,
    val unit: String
) {
    val displayValueAndUnit: String
        get() = when {
            unit.isEmpty() -> valueStr
            valueStr.endsWith(unit) -> valueStr
            else -> "$valueStr $unit"
        }

    companion object {
        fun fromJsonArray(arr: JSONArray?): List<PhysicalConstantItem> {
            if (arr == null || arr.length() == 0) return emptyList()
            val list = ArrayList<PhysicalConstantItem>(arr.length())
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                list.add(
                    PhysicalConstantItem(
                        number = o.optInt("number", i + 1),
                        symbol = o.optString("symbol", ""),
                        text = o.optString("text", ""),
                        sub = o.optString("sub", ""),
                        italic = o.optBoolean("italic", true),
                        asciiAlias = o.optString("asciiAlias", ""),
                        name = o.optString("name", ""),
                        valueStr = o.optString("valueStr", ""),
                        unit = o.optString("unit", "")
                    )
                )
            }
            return list
        }

        fun fromJsonResponse(raw: String): List<PhysicalConstantItem> {
            if (raw.isEmpty()) return emptyList()
            return try {
                val obj = JSONObject(raw)
                fromJsonArray(obj.optJSONArray("constants"))
            } catch (_: Exception) {
                emptyList()
            }
        }
    }
}

data class TableRow(
    val x: Double,
    val y: Double,
    val valid: Boolean,
    val xStr: String,
    val yStr: String,
    val y2: Double = 0.0,
    val valid2: Boolean = false,
    val y2Str: String = ""
) {
    companion object {
        fun fromJsonArray(arr: JSONArray?): List<TableRow> {
            if (arr == null || arr.length() == 0) return emptyList()
            val list = ArrayList<TableRow>(arr.length())
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                val x = o.optDouble("x", Double.NaN)
                val y = o.optDouble("y", Double.NaN)
                val valid = o.optBoolean("valid", false)
                val y2 = o.optDouble("y2", 0.0)
                val valid2 = o.optBoolean("valid2", false) && y2.isFinite()
                list.add(
                    TableRow(
                        x = x,
                        y = y,
                        valid = valid,
                        xStr = o.optString("xStr", ""),
                        yStr = o.optString("yStr", if (valid) "" else "Indef."),
                        y2 = if (y2.isFinite()) y2 else 0.0,
                        valid2 = valid2,
                        y2Str = o.optString("y2Str", "")
                    )
                )
            }
            return list
        }
    }
}

data class PlotPoint(
    val x: Double,
    val y: Double,
    val valid: Boolean
) {
    companion object {
        fun fromJsonArray(arr: JSONArray?): List<PlotPoint> {
            if (arr == null || arr.length() == 0) return emptyList()
            val list = ArrayList<PlotPoint>(arr.length())
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                val x = o.optDouble("x", Double.NaN)
                val y = o.optDouble("y", Double.NaN)
                val valid = o.optBoolean("valid", false) && x.isFinite() && y.isFinite()
                list.add(PlotPoint(x = x, y = y, valid = valid))
            }
            return list
        }
    }
}

data class SolutionLine(
    val x: Double,
    val label: String
) {
    companion object {
        fun fromJsonArray(arr: JSONArray?): List<SolutionLine> {
            if (arr == null || arr.length() == 0) return emptyList()
            val list = ArrayList<SolutionLine>(arr.length())
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                val x = o.optDouble("x", Double.NaN)
                if (x.isFinite()) {
                    list.add(SolutionLine(x = x, label = o.optString("label", "")))
                }
            }
            return list
        }
    }
}

data class TableEvalResult(
    val ok: Boolean = false,
    val error: String = "",
    val isEquation: Boolean = false,
    val table: List<TableRow> = emptyList(),
    val curve: List<PlotPoint> = emptyList(),
    val roots: List<Double> = emptyList(),
    val solutionLines: List<SolutionLine> = emptyList(),
    val solutionNote: String = "",
    val lhsLabel: String = "",
    val rhsLabel: String = ""
) {
    companion object {
        fun fromJson(raw: String): TableEvalResult {
            if (raw.isEmpty()) {
                return TableEvalResult(ok = false, error = "Sin respuesta del motor")
            }
            return try {
                val obj = JSONObject(raw)
                val rootsArr = obj.optJSONArray("roots")
                val rootsList = if (rootsArr != null && rootsArr.length() > 0) {
                    ArrayList<Double>(rootsArr.length()).apply {
                        for (i in 0 until rootsArr.length()) {
                            val v = rootsArr.optDouble(i, Double.NaN)
                            if (v.isFinite()) add(v)
                        }
                    }
                } else {
                    emptyList()
                }
                TableEvalResult(
                    ok = obj.optBoolean("ok", false),
                    error = obj.optString("error", ""),
                    isEquation = obj.optBoolean("isEquation", false),
                    table = TableRow.fromJsonArray(obj.optJSONArray("table")),
                    curve = PlotPoint.fromJsonArray(obj.optJSONArray("curve")),
                    roots = rootsList,
                    solutionLines = SolutionLine.fromJsonArray(obj.optJSONArray("solutionLines")),
                    solutionNote = obj.optString("solutionNote", ""),
                    lhsLabel = obj.optString("lhsLabel", ""),
                    rhsLabel = obj.optString("rhsLabel", "")
                )
            } catch (_: Exception) {
                TableEvalResult(ok = false, error = "Error al interpretar la tabla")
            }
        }
    }
}

data class VariableItem(
    val name: String,
    val hasValue: Boolean,
    val displayText: String,
    val isUserDefined: Boolean
) {
    companion object {
        fun fromJsonArray(arr: JSONArray?): List<VariableItem> {
            if (arr == null || arr.length() == 0) return emptyList()
            val list = ArrayList<VariableItem>(arr.length())
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                list.add(
                    VariableItem(
                        name = o.optString("name", ""),
                        hasValue = o.optBoolean("hasValue", false),
                        displayText = o.optString("displayText", "0"),
                        isUserDefined = o.optBoolean("isUserDefined", false)
                    )
                )
            }
            return list
        }
    }
}

data class HistoryItem(
    val index: Int,
    val inputSlot: SlotNode,
    val outputSlot: SlotNode,
    val outputCopyText: String,
    val outputCopyLatex: String = "",
    val outputCopyTypst: String = "",
    val isEquation: Boolean = false,
    val solutionNote: String = "",
    val solutions: List<SolutionItem> = emptyList(),
    val isSystem: Boolean = false,
    val systemEquations: List<SlotNode> = emptyList(),
    val systemResult: SystemModeResult = SystemModeResult()
) {
    companion object {
        fun fromJsonArray(arr: JSONArray?): List<HistoryItem> {
            if (arr == null || arr.length() == 0) return emptyList()
            val list = ArrayList<HistoryItem>(arr.length())
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                val outPlain = o.optString("outputCopyText", "")
                val sysEqArr = o.optJSONArray("systemEquations")
                val sysEqs = if (sysEqArr != null && sysEqArr.length() > 0) {
                    ArrayList<SlotNode>(sysEqArr.length()).apply {
                        for (j in 0 until sysEqArr.length()) {
                            val eqObj = sysEqArr.optJSONObject(j) ?: continue
                            val slotObj = eqObj.optJSONObject("slot") ?: eqObj
                            add(SlotNode.fromJson(slotObj))
                        }
                    }
                } else {
                    emptyList()
                }
                list.add(
                    HistoryItem(
                        index = o.optInt("index", i),
                        inputSlot = SlotNode.fromJson(o.optJSONObject("inputSlot")),
                        outputSlot = SlotNode.fromJson(o.optJSONObject("outputSlot")),
                        outputCopyText = outPlain,
                        outputCopyLatex = o.optString("outputCopyLatex", outPlain),
                        outputCopyTypst = o.optString("outputCopyTypst", outPlain),
                        isEquation = o.optBoolean("isEquation", false),
                        solutionNote = o.optString("solutionNote", ""),
                        solutions = SolutionItem.fromJsonArray(o.optJSONArray("solutions")),
                        isSystem = o.optBoolean("isSystem", false),
                        systemEquations = sysEqs,
                        systemResult = SystemModeResult.fromJson(o.optJSONObject("systemResult"))
                    )
                )
            }
            return list
        }
    }
}

data class EngineState(
    val inputSlot: SlotNode = SlotNode(0, emptyList()),
    val outputSlot: SlotNode = SlotNode.EMPTY,
    val outputCopyText: String = "",
    val outputCopyLatex: String = "",
    val outputCopyTypst: String = "",
    val hasResult: Boolean = false,
    val isFractionOutput: Boolean = false,
    val isEquationMode: Boolean = false,
    val hasPreview: Boolean = false,
    val previewSlot: SlotNode = SlotNode.EMPTY,
    val solutions: List<SolutionItem> = emptyList(),
    val solutionNote: String = "",
    val variables: List<VariableItem> = emptyList(),
    val cursor: CursorState = CursorState(),
    val isError: Boolean = false,
    val errorMessage: String = "",
    val indicators: Indicators = Indicators(),
    val history: List<HistoryItem> = emptyList(),
    val serializedHistory: String = "",
    val historyVersion: Long = 0L,
    val system: SystemModeState = SystemModeState(),
    val pasteResult: PasteResult? = null,
    val actionMessage: String = ""
) {
    val hasEquationOutput: Boolean
        get() = !isError && (solutions.isNotEmpty() || solutionNote.isNotEmpty())

    companion object {
        fun fromJson(raw: String, previous: EngineState? = null): EngineState {
            if (raw.isEmpty()) return EngineState()
            return try {
                val obj = JSONObject(raw)
                val outPlain = obj.optString("outputCopyText", "")
                val historyUnchanged = obj.optBoolean("historyUnchanged", false) && previous != null
                val history = if (historyUnchanged) {
                    previous!!.history
                } else {
                    HistoryItem.fromJsonArray(obj.optJSONArray("history"))
                }
                val serializedHistory = if (historyUnchanged) {
                    previous!!.serializedHistory
                } else {
                    obj.optString("serializedHistory", "")
                }
                EngineState(
                    inputSlot = SlotNode.fromJson(obj.optJSONObject("inputSlot")),
                    outputSlot = SlotNode.fromJson(obj.optJSONObject("outputSlot")),
                    outputCopyText = outPlain,
                    outputCopyLatex = obj.optString("outputCopyLatex", outPlain),
                    outputCopyTypst = obj.optString("outputCopyTypst", outPlain),
                    hasResult = obj.optBoolean("hasResult", false),
                    isFractionOutput = obj.optBoolean("isFractionOutput", false),
                    isEquationMode = obj.optBoolean("isEquationMode", false),
                    hasPreview = obj.optBoolean("hasPreview", false),
                    previewSlot = SlotNode.fromJson(obj.optJSONObject("previewSlot")),
                    solutions = SolutionItem.fromJsonArray(obj.optJSONArray("solutions")),
                    solutionNote = obj.optString("solutionNote", ""),
                    variables = VariableItem.fromJsonArray(obj.optJSONArray("variables")),
                    cursor = CursorState.fromJson(obj.optJSONObject("cursor")),
                    isError = obj.optBoolean("isError", false),
                    errorMessage = obj.optString("errorMessage", ""),
                    indicators = Indicators.fromJson(obj.optJSONObject("indicators")),
                    history = history,
                    serializedHistory = serializedHistory,
                    historyVersion = obj.optLong("historyVersion", previous?.historyVersion ?: 0L),
                    system = SystemModeState.fromJson(obj.optJSONObject("system")),
                    pasteResult = PasteResult.fromJson(obj.optJSONObject("pasteResult")),
                    actionMessage = obj.optString("actionMessage", "")
                )
            } catch (_: Exception) {
                EngineState(
                    isError = true,
                    errorMessage = "Error interno de estado"
                )
            }
        }
    }
}
