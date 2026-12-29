package com.calcular.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class EngineStateTest {

    @Test
    fun parseNormalCalculationState() {
        val json = """
            {
              "inputSlot": {
                "slotId": 0,
                "nodes": [
                  {"kind": "frac", "num": {"slotId": 1, "nodes": [{"kind": "text", "text": "1", "italic": false}]}, "den": {"slotId": 2, "nodes": [{"kind": "text", "text": "2", "italic": false}]}},
                  {"kind": "op", "text": "+"},
                  {"kind": "const", "text": "π", "sub": "", "italic": true}
                ]
              },
              "outputSlot": {
                "slotId": 10,
                "nodes": [{"kind": "text", "text": "3.641592654", "italic": false}]
              },
              "outputCopyText": "3.641592654",
              "outputCopyLatex": "\\frac{1}{2} + \\pi = 3.641592654",
              "outputCopyTypst": "frac(1, 2) + pi = 3.641592654",
              "hasResult": true,
              "isFractionOutput": false,
              "isEquationMode": false,
              "hasPreview": true,
              "previewSlot": {
                "slotId": 11,
                "nodes": [{"kind": "text", "text": "3.64159", "italic": false}]
              },
              "cursor": {"slotId": 0, "offset": 3, "visible": true},
              "isError": false,
              "errorMessage": "",
              "indicators": {
                "shift": false,
                "mem": true,
                "cmplx": true,
                "angleMode": "Rad",
                "roundingMode": "Fix_4",
                "decimalSeparator": ",",
                "preferDecimals": true,
                "polarOutput": true
              },
              "variables": [
                {"name": "Ans", "hasValue": true, "displayText": "3,6416", "isUserDefined": false},
                {"name": "A", "hasValue": true, "displayText": "42", "isUserDefined": true}
              ],
              "historyVersion": 3
            }
        """.trimIndent()

        val state = EngineState.fromJson(json)

        assertFalse(state.isError)
        assertTrue(state.hasResult)
        assertFalse(state.isEquationMode)
        assertFalse(state.hasEquationOutput)
        assertTrue(state.hasPreview)
        assertEquals(3, state.inputSlot.nodes.size)
        val frac = state.inputSlot.nodes[0] as MathNode.Frac
        assertEquals(1, frac.num.slotId)
        assertEquals(MathNode.Text("1", false), frac.num.nodes.single())
        assertEquals(MathNode.Text("2", false), frac.den.nodes.single())
        assertEquals(MathNode.Op("+"), state.inputSlot.nodes[1])
        assertEquals(MathNode.Const("π", "", true), state.inputSlot.nodes[2])

        assertEquals("3.641592654", state.outputCopyText)
        assertEquals("\\frac{1}{2} + \\pi = 3.641592654", state.outputCopyLatex)
        assertEquals("frac(1, 2) + pi = 3.641592654", state.outputCopyTypst)
        assertEquals(CursorState(slotId = 0, offset = 3, visible = true), state.cursor)

        assertTrue(state.indicators.mem)
        assertTrue(state.indicators.cmplx)
        assertEquals("Rad", state.indicators.angleMode)
        assertEquals("Fix_4", state.indicators.roundingMode)
        assertTrue(state.indicators.isFix)
        assertEquals(",", state.indicators.decimalSeparator)
        assertTrue(state.indicators.preferDecimals)
        assertTrue(state.indicators.polarOutput)

        assertEquals(2, state.variables.size)
        assertEquals("Ans", state.variables[0].name)
        assertTrue(state.variables[1].isUserDefined)
        assertEquals(3L, state.historyVersion)
    }

    @Test
    fun parseEquationSolutionsAndCopyFallbacks() {
        val json = """
            {
              "inputSlot": {
                "slotId": 0,
                "nodes": [
                  {"kind": "pow", "base": {"slotId": 1, "nodes": [{"kind": "var", "text": "x"}]}, "exp": {"slotId": 2, "nodes": [{"kind": "text", "text": "2", "italic": false}]}},
                  {"kind": "op", "text": "+"},
                  {"kind": "text", "text": "1", "italic": false},
                  {"kind": "eq"},
                  {"kind": "text", "text": "0", "italic": false}
                ]
              },
              "isEquationMode": true,
              "hasResult": true,
              "solutionNote": "2 soluciones complejas",
              "solutions": [
                {
                  "label": "x₁",
                  "exactSlot": {"slotId": 20, "nodes": [{"kind": "text", "text": "i", "italic": true}]},
                  "decimalSlot": {"slotId": 21, "nodes": [{"kind": "text", "text": "1i", "italic": false}]},
                  "exactCopyText": "i",
                  "decimalCopyText": "1i",
                  "exactCopyLatex": "x_1 = i",
                  "exactCopyTypst": "x_1 = i",
                  "decimalCopyLatex": "x_1 = 1i",
                  "decimalCopyTypst": "x_1 = 1i",
                  "isComplex": true
                },
                {
                  "label": "x₂",
                  "exactSlot": {"slotId": 22, "nodes": []},
                  "decimalSlot": {"slotId": 23, "nodes": [{"kind": "text", "text": "-i", "italic": true}]},
                  "exactCopyText": "",
                  "decimalCopyText": "-i",
                  "isComplex": true
                }
              ]
            }
        """.trimIndent()

        val state = EngineState.fromJson(json)
        assertTrue(state.isEquationMode)
        assertTrue(state.hasEquationOutput)
        assertEquals("2 soluciones complejas", state.solutionNote)
        assertEquals(2, state.solutions.size)

        val s1 = state.solutions[0]
        assertEquals("x₁", s1.label)
        assertTrue(s1.isComplex)
        assertEquals("i", s1.plain(exact = true))
        assertEquals("1i", s1.plain(exact = false))
        assertEquals("x_1 = i", s1.latex(exact = true))
        assertEquals("x_1 = 1i", s1.typst(exact = false))

        val s2 = state.solutions[1]
        assertEquals("-i", s2.plain(exact = true))
        assertEquals("-i", s2.latex(exact = true))
        assertEquals("-i", s2.typst(exact = false))
    }

    @Test
    fun parseNewSumProdAbsAndAllMathNodeKinds() {
        val json = """
            {
              "inputSlot": {
                "slotId": 0,
                "nodes": [
                  {
                    "kind": "sum",
                    "expr": {"slotId": 1, "nodes": [{"kind": "var", "text": "x"}]},
                    "lower": {"slotId": 2, "nodes": [{"kind": "text", "text": "1", "italic": false}]},
                    "upper": {"slotId": 3, "nodes": [{"kind": "text", "text": "10", "italic": false}]}
                  },
                  {
                    "kind": "prod",
                    "expr": {"slotId": 4, "nodes": [{"kind": "var", "text": "x"}]},
                    "lower": {"slotId": 5, "nodes": [{"kind": "text", "text": "1", "italic": false}]},
                    "upper": {"slotId": 6, "nodes": [{"kind": "text", "text": "5", "italic": false}]}
                  },
                  {
                    "kind": "abs",
                    "body": {
                      "slotId": 7,
                      "nodes": [
                        {"kind": "op", "text": "−"},
                        {"kind": "text", "text": "7", "italic": false}
                      ]
                    }
                  },
                  {"kind": "func", "text": "arg", "sup": ""},
                  {"kind": "op", "text": "mod"},
                  {"kind": "op", "text": "nCr"},
                  {"kind": "op", "text": "nPr"},
                  {"kind": "sqrt", "body": {"slotId": 8, "nodes": [{"kind": "text", "text": "2", "italic": false}]}},
                  {"kind": "nthroot", "index": {"slotId": 9, "nodes": [{"kind": "text", "text": "3", "italic": false}]}, "body": {"slotId": 10, "nodes": [{"kind": "text", "text": "8", "italic": false}]}},
                  {"kind": "pow10", "exp": {"slotId": 11, "nodes": [{"kind": "text", "text": "3", "italic": false}]}},
                  {"kind": "logn", "base": {"slotId": 12, "nodes": [{"kind": "text", "text": "2", "italic": false}]}, "arg": {"slotId": 13, "nodes": [{"kind": "text", "text": "8", "italic": false}]}},
                  {"kind": "deriv", "expr": {"slotId": 14, "nodes": [{"kind": "var", "text": "x"}]}, "at": {"slotId": 15, "nodes": [{"kind": "text", "text": "1", "italic": false}]}},
                  {"kind": "integ", "expr": {"slotId": 16, "nodes": [{"kind": "var", "text": "x"}]}, "lower": {"slotId": 17, "nodes": [{"kind": "text", "text": "0", "italic": false}]}, "upper": {"slotId": 18, "nodes": [{"kind": "text", "text": "1", "italic": false}]}},
                  {"kind": "newline"},
                  {"kind": "future_unknown", "text": "?"}
                ]
              }
            }
        """.trimIndent()

        val nodes = EngineState.fromJson(json).inputSlot.nodes
        assertEquals(15, nodes.size)

        val sum = nodes[0] as MathNode.Sum
        assertEquals(1, sum.expr.slotId)
        assertEquals(MathNode.Var("x"), sum.expr.nodes.single())
        assertEquals(MathNode.Text("1", false), sum.lower.nodes.single())
        assertEquals(MathNode.Text("10", false), sum.upper.nodes.single())

        val prod = nodes[1] as MathNode.Prod
        assertEquals(4, prod.expr.slotId)
        assertEquals(MathNode.Var("x"), prod.expr.nodes.single())
        assertEquals(MathNode.Text("1", false), prod.lower.nodes.single())
        assertEquals(MathNode.Text("5", false), prod.upper.nodes.single())

        val abs = nodes[2] as MathNode.Abs
        assertEquals(7, abs.body.slotId)
        assertEquals(2, abs.body.nodes.size)
        assertEquals(MathNode.Op("−"), abs.body.nodes[0])
        assertEquals(MathNode.Text("7", false), abs.body.nodes[1])

        assertEquals(MathNode.Func("arg", ""), nodes[3])
        assertEquals(MathNode.Op("mod"), nodes[4])
        assertEquals(MathNode.Op("nCr"), nodes[5])
        assertEquals(MathNode.Op("nPr"), nodes[6])
        assertTrue(nodes[7] is MathNode.Sqrt)
        assertTrue(nodes[8] is MathNode.NthRoot)
        assertTrue(nodes[9] is MathNode.Pow10)
        assertTrue(nodes[10] is MathNode.LogN)
        assertTrue(nodes[11] is MathNode.Deriv)
        assertTrue(nodes[12] is MathNode.Integ)
        assertEquals(MathNode.Newline, nodes[13])
        assertEquals(MathNode.Text("?", false), nodes[14])
    }

    @Test
    fun parseHistoryItemWithSystemEntry() {
        val json = """
            {
              "historyVersion": 5,
              "serializedHistory": "[{\"sys\":1}]",
              "history": [
                {
                  "index": 0,
                  "isSystem": true,
                  "outputCopyText": "x = 2, y = 1",
                  "outputCopyLatex": "\\begin{cases} 2x + y = 5 \\\\ x - y = 1 \\end{cases}",
                  "outputCopyTypst": "cases(2x + y = 5, x - y = 1)",
                  "systemEquations": [
                    {"index": 0, "slot": {"slotId": 1000, "nodes": [{"kind": "text", "text": "2x+y=5", "italic": false}]}},
                    {"slotId": 1001, "nodes": [{"kind": "text", "text": "x-y=1", "italic": false}]}
                  ],
                  "systemResult": {
                    "status": "unique",
                    "message": "Solución única",
                    "isNonlinear": false,
                    "copyLatex": "\\begin{cases} x = 2 \\\\ y = 1 \\end{cases}",
                    "copyTypst": "cases(x = 2, y = 1)",
                    "sets": [
                      [
                        {
                          "label": "x",
                          "exactSlot": {"slotId": 1, "nodes": [{"kind": "text", "text": "2", "italic": false}]},
                          "decimalSlot": {"slotId": 2, "nodes": [{"kind": "text", "text": "2", "italic": false}]},
                          "exactCopyText": "2",
                          "decimalCopyText": "2"
                        },
                        {
                          "label": "y",
                          "exactSlot": {"slotId": 3, "nodes": [{"kind": "text", "text": "1", "italic": false}]},
                          "decimalSlot": {"slotId": 4, "nodes": [{"kind": "text", "text": "1", "italic": false}]},
                          "exactCopyText": "1",
                          "decimalCopyText": "1"
                        }
                      ]
                    ]
                  }
                }
              ]
            }
        """.trimIndent()

        val state = EngineState.fromJson(json)
        assertEquals(1, state.history.size)
        val item = state.history[0]
        assertTrue(item.isSystem)
        assertEquals(0, item.index)
        assertEquals("x = 2, y = 1", item.outputCopyText)
        assertTrue(item.outputCopyLatex.contains("\\begin{cases}"))
        assertTrue(item.outputCopyTypst.contains("cases("))
        assertEquals(2, item.systemEquations.size)
        assertEquals(1000, item.systemEquations[0].slotId)
        assertEquals(1001, item.systemEquations[1].slotId)
        assertEquals("unique", item.systemResult.status)
        assertFalse(item.systemResult.isNonlinear)
        assertEquals(1, item.systemResult.sets.size)
        assertEquals(2, item.systemResult.sets[0].values.size)
        assertEquals("x", item.systemResult.sets[0].values[0].label)
        assertEquals("2", item.systemResult.sets[0].values[0].exactCopyText)
        assertEquals("y", item.systemResult.sets[0].values[1].label)
        assertEquals("1", item.systemResult.sets[0].values[1].exactCopyText)
    }

    @Test
    fun incrementalHistoryUnchangedReusesPreviousHistory() {
        val initialJson = """
            {
              "historyVersion": 7,
              "serializedHistory": "saved-blob-v7",
              "history": [
                {
                  "index": 0,
                  "inputSlot": {"slotId": 0, "nodes": [{"kind": "text", "text": "2+2", "italic": false}]},
                  "outputSlot": {"slotId": 1, "nodes": [{"kind": "text", "text": "4", "italic": false}]},
                  "outputCopyText": "4"
                }
              ]
            }
        """.trimIndent()

        val prev = EngineState.fromJson(initialJson)
        assertEquals(1, prev.history.size)
        assertEquals("saved-blob-v7", prev.serializedHistory)
        assertEquals(7L, prev.historyVersion)

        val incrementalJson = """
            {
              "inputSlot": {"slotId": 0, "nodes": [{"kind": "text", "text": "9", "italic": false}]},
              "historyUnchanged": true,
              "historyVersion": 7
            }
        """.trimIndent()

        val next = EngineState.fromJson(incrementalJson, previous = prev)
        assertSame(prev.history, next.history)
        assertEquals("saved-blob-v7", next.serializedHistory)
        assertEquals(7L, next.historyVersion)
        assertEquals(MathNode.Text("9", false), next.inputSlot.nodes.single())

        // Without previous state, historyUnchanged gracefully yields empty history
        val cold = EngineState.fromJson(incrementalJson, previous = null)
        assertTrue(cold.history.isEmpty())
        assertEquals("", cold.serializedHistory)

        // When historyUnchanged is false, new history replaces previous
        val updatedJson = """
            {
              "historyUnchanged": false,
              "historyVersion": 8,
              "serializedHistory": "saved-blob-v8",
              "history": []
            }
        """.trimIndent()
        val cleared = EngineState.fromJson(updatedJson, previous = prev)
        assertTrue(cleared.history.isEmpty())
        assertEquals("saved-blob-v8", cleared.serializedHistory)
        assertEquals(8L, cleared.historyVersion)
    }

    @Test
    fun parseTableEvalResultAndPlotFiltering() {
        val raw = """
            {
              "ok": true,
              "error": "",
              "isEquation": true,
              "table": [
                {"x": -1.0, "y": 0.0, "valid": true, "xStr": "-1", "yStr": "0"},
                {"x": 0.0, "y": null, "valid": false, "xStr": "0", "yStr": "Indef."}
              ],
              "curve": [
                {"x": -1.0, "y": 0.0, "valid": true},
                {"x": 0.0, "y": 1.0, "valid": false},
                {"x": 1.0, "y": 2.5, "valid": true}
              ],
              "roots": [-1.0, 1.0]
            }
        """.trimIndent()

        val result = TableEvalResult.fromJson(raw)
        assertTrue(result.ok)
        assertEquals("", result.error)
        assertTrue(result.isEquation)
        assertEquals(2, result.table.size)
        assertTrue(result.table[0].valid)
        assertEquals(-1.0, result.table[0].x, 1e-12)
        assertEquals(0.0, result.table[0].y, 1e-12)
        assertFalse(result.table[1].valid)
        assertEquals("Indef.", result.table[1].yStr)

        assertEquals(3, result.curve.size)
        assertTrue(result.curve[0].valid)
        assertFalse(result.curve[1].valid)
        assertTrue(result.curve[2].valid)
        assertEquals(2.5, result.curve[2].y, 1e-12)

        assertEquals(listOf(-1.0, 1.0), result.roots)
    }

    @Test
    fun parseTableEvalResultHandlesEmptyAndMalformedJson() {
        val empty = TableEvalResult.fromJson("")
        assertFalse(empty.ok)
        assertTrue(empty.error.isNotEmpty())

        val broken = TableEvalResult.fromJson("{not-json")
        assertFalse(broken.ok)
        assertTrue(broken.error.isNotEmpty())
    }

    @Test
    fun parseAllowDenomRadicalsAndEquationSolutionLines() {
        val defaultState = EngineState.fromJson("""{"indicators": {}}""")
        assertFalse(defaultState.indicators.allowDenomRadicals)

        val enabledState = EngineState.fromJson("""{"indicators": {"allowDenomRadicals": true}}""")
        assertTrue(enabledState.indicators.allowDenomRadicals)

        val raw = """
            {
              "ok": true,
              "error": "",
              "isEquation": true,
              "lhsLabel": "x²",
              "rhsLabel": "1",
              "solutionNote": "",
              "table": [
                {"x": 2.0, "y": 4.0, "valid": true, "xStr": "2", "yStr": "4", "y2": 1.0, "valid2": true, "y2Str": "1"},
                {"x": 0.0, "y": 0.0, "valid": true, "xStr": "0", "yStr": "0", "y2": 0.0, "valid2": false, "y2Str": "Indef."}
              ],
              "curve": [],
              "roots": [-1.0, 1.0],
              "solutionLines": [
                {"x": -1.0, "label": "-1"},
                {"x": 1.0, "label": "1"}
              ]
            }
        """.trimIndent()

        val result = TableEvalResult.fromJson(raw)
        assertTrue(result.ok)
        assertTrue(result.isEquation)
        assertEquals("x²", result.lhsLabel)
        assertEquals("1", result.rhsLabel)
        assertEquals("", result.solutionNote)
        assertTrue(result.curve.isEmpty())
        assertEquals(2, result.solutionLines.size)
        assertEquals(-1.0, result.solutionLines[0].x, 1e-12)
        assertEquals("-1", result.solutionLines[0].label)
        assertEquals(1.0, result.solutionLines[1].x, 1e-12)
        assertEquals("1", result.solutionLines[1].label)

        assertTrue(result.table[0].valid2)
        assertEquals(1.0, result.table[0].y2, 1e-12)
        assertEquals("1", result.table[0].y2Str)
        assertFalse(result.table[1].valid2)
        assertEquals("Indef.", result.table[1].y2Str)

        val complexOnly = TableEvalResult.fromJson(
            """{"ok": true, "isEquation": true, "solutionNote": "Solo soluciones complejas (sin rectas reales)", "solutionLines": []}"""
        )
        assertTrue(complexOnly.solutionLines.isEmpty())
        assertEquals("Solo soluciones complejas (sin rectas reales)", complexOnly.solutionNote)
    }

    @Test
    fun parsePhysicalConstantsAndDisplayFormatting() {
        val raw = """
            {
              "constants": [
                {
                  "number": 1,
                  "symbol": "mₚ",
                  "text": "m",
                  "sub": "p",
                  "italic": true,
                  "asciiAlias": "mp",
                  "name": "Masa del protón",
                  "valueStr": "1.67262192369×10⁻²⁷",
                  "unit": "kg"
                },
                {
                  "number": 6,
                  "symbol": "α",
                  "text": "α",
                  "sub": "",
                  "italic": true,
                  "asciiAlias": "alpha",
                  "name": "Constante de estructura fina",
                  "valueStr": "7.2973525693×10⁻³",
                  "unit": ""
                },
                {
                  "number": 28,
                  "symbol": "c₀",
                  "text": "c",
                  "sub": "0",
                  "italic": true,
                  "asciiAlias": "c0",
                  "name": "Velocidad de la luz",
                  "valueStr": "299792458 m/s",
                  "unit": "m/s"
                }
              ]
            }
        """.trimIndent()

        val items = PhysicalConstantItem.fromJsonResponse(raw)
        assertEquals(3, items.size)

        assertEquals(1, items[0].number)
        assertEquals("mₚ", items[0].symbol)
        assertEquals("m", items[0].text)
        assertEquals("p", items[0].sub)
        assertTrue(items[0].italic)
        assertEquals("mp", items[0].asciiAlias)
        assertEquals("Masa del protón", items[0].name)
        assertEquals("1.67262192369×10⁻²⁷ kg", items[0].displayValueAndUnit)

        assertEquals("7.2973525693×10⁻³", items[1].displayValueAndUnit)
        // Avoid duplicating unit if valueStr already ends with it
        assertEquals("299792458 m/s", items[2].displayValueAndUnit)

        assertTrue(PhysicalConstantItem.fromJsonResponse("").isEmpty())
        assertTrue(PhysicalConstantItem.fromJsonResponse("{broken").isEmpty())
    }

    @Test
    fun parsePasteResultAndSystemModeState() {
        val json = """
            {
              "pasteResult": {
                "ok": true,
                "format": "latex",
                "kind": "system",
                "message": "Sistema pegado (2 ecuaciones)"
              },
              "system": {
                "active": true,
                "activeEqIndex": 1,
                "useExact": false,
                "equations": [
                  {"index": 0, "slot": {"slotId": 1000, "nodes": [{"kind": "text", "text": "x+y=3", "italic": false}]}},
                  {"index": 1, "slot": {"slotId": 1001, "nodes": [{"kind": "text", "text": "x-y=1", "italic": false}]}}
                ],
                "cursor": {"slotId": 1001, "offset": 1, "visible": true},
                "result": {"status": "none", "message": "", "isNonlinear": false, "sets": []}
              }
            }
        """.trimIndent()

        val state = EngineState.fromJson(json)
        assertNotNull(state.pasteResult)
        assertTrue(state.pasteResult!!.ok)
        assertEquals("latex", state.pasteResult!!.format)
        assertEquals("system", state.pasteResult!!.kind)

        assertTrue(state.system.active)
        assertEquals(1, state.system.activeEqIndex)
        assertFalse(state.system.useExact)
        assertEquals(2, state.system.equations.size)
        assertEquals(CursorState(1001, 1, true), state.system.cursor)
    }

    @Test
    fun malformedAndEmptyJsonResilience() {
        val empty = EngineState.fromJson("")
        assertFalse(empty.isError)
        assertNull(empty.pasteResult)
        assertTrue(empty.inputSlot.nodes.isEmpty())

        val malformed = EngineState.fromJson("{not valid json")
        assertTrue(malformed.isError)
        assertTrue(malformed.errorMessage.isNotEmpty())
        assertFalse(malformed.hasEquationOutput)

        val truncated = EngineState.fromJson("""{"inputSlot": {"slotId": 0""")
        assertTrue(truncated.isError)
        assertTrue(truncated.errorMessage.isNotEmpty())
    }

    @Test
    fun factOutputAndActionMessageParsing() {
        val defaultState = EngineState.fromJson("""{"indicators":{}}""")
        assertFalse(defaultState.indicators.factOutput)
        assertEquals("", defaultState.actionMessage)

        val populated = EngineState.fromJson(
            """{"indicators":{"factOutput":true},"actionMessage":"17 es un número primo"}"""
        )
        assertTrue(populated.indicators.factOutput)
        assertEquals("17 es un número primo", populated.actionMessage)
    }

    @Test
    fun previousPreservedOnEmptyAndCorruptAndDeltaReuse() {
        val base = EngineState.fromJson(
            """
            {
              "variablesUnchanged": false,
              "systemUnchanged": false,
              "solutionStatus": "complex_only",
              "hasComplexSolutions": true,
              "indicators": {"roundingMode": "Fix_3", "fixDigits": 3, "roundingPreview": "3,142", "decimalSeparator": ","},
              "variables": [{"name": "X", "displayLabel": "x", "isItalic": true, "defined": true, "displayValue": "7", "exactCopyText": "7", "decimalCopyText": "7"}],
              "system": {"active": true, "activeEqIndex": 0, "useExact": true, "canAddEquation": false, "equations": [], "result": {"status": "none"}}
            }
            """.trimIndent()
        )
        assertEquals("complex_only", base.solutionStatus)
        assertTrue(base.hasComplexSolutions)
        assertEquals(3, base.indicators.fixDigits)
        assertEquals("3,142", base.indicators.roundingPreview)
        assertFalse(base.system.canAddEquation)
        assertEquals("x", base.variables[0].displayLabel)
        assertTrue(base.variables[0].isItalic)

        val delta = EngineState.fromJson(
            """{"variablesUnchanged": true, "systemUnchanged": true, "indicators": {}}""",
            previous = base
        )
        assertEquals(base.variables, delta.variables)
        assertEquals(base.system, delta.system)

        val emptyWithPrev = EngineState.fromJson("", previous = base)
        assertEquals(base, emptyWithPrev)

        val corruptWithPrev = EngineState.fromJson("{broken", previous = base)
        assertTrue(corruptWithPrev.isError)
        assertEquals(base.variables, corruptWithPrev.variables)
    }

    @Test
    fun tablePointCopyAndDepthCapParsing() {
        val tbl = TableEvalResult.fromJson(
            """
            {
              "ok": true,
              "tableTruncated": true,
              "suggestedYMin": -2.5,
              "suggestedYMax": 2.5,
              "yIntercept": {"x": 0.0, "y": 0.0, "label": "0"},
              "extrema": [{"x": 1.57, "y": 1.0, "kind": "max", "label": "1"}],
              "table": [
                {"x": 0.0, "xStr": "0", "y": 0.0, "yStr": "0", "valid": true, "isEqMatch": true},
                {"x": 1.0, "xStr": "1", "y": "NaN", "yStr": "Error", "valid": false, "isEqMatch": false}
              ],
              "curve": [
                {"x": -1.0, "y": -1.0, "valid": true, "breakBefore": false},
                {"x": 1.0, "y": 1.0, "valid": true, "breakBefore": true}
              ]
            }
            """.trimIndent()
        )
        assertTrue(tbl.ok)
        assertTrue(tbl.tableTruncated)
        assertEquals(-2.5, tbl.suggestedYMin, 1e-9)
        assertEquals(2.5, tbl.suggestedYMax, 1e-9)
        assertEquals("0", tbl.yIntercept?.label)
        assertEquals(1, tbl.extrema.size)
        assertTrue(tbl.extrema[0].isMax)
        assertTrue(tbl.table[0].isEqMatch)
        assertFalse(tbl.table[1].valid)
        assertTrue(tbl.curve[1].breakBefore)

        val pt = PointEvalResult.fromJson("""{"ok":true,"x":2.0,"y":4.0,"valid":true,"xLabel":"2","yLabel":"4"}""")
        assertTrue(pt.ok && pt.valid)
        assertEquals(4.0, pt.y, 1e-9)
        assertEquals("4", pt.yLabel)

        val cp = CopyExportResult.fromJson("""{"ok":true,"plain":"1/2","latex":"\\frac{1}{2}","typst":"frac(1, 2)"}""")
        assertTrue(cp.ok)
        assertEquals("1/2", cp.plain)
        assertEquals("\\frac{1}{2}", cp.latex)
        assertEquals("frac(1, 2)", cp.typst)

        val cItems = PhysicalConstantItem.fromJsonResponse(
            """{"constants":[{"number":1,"symbol":"c₀","text":"c","sub":"0","italic":true,"asciiAlias":"c0","name":"Velocidad de la luz","valueStr":"299792458","unit":"m/s","displayValueAndUnit":"299792458 m/s","searchHaystack":"1 c0 velocidad de la luz m/s"}]}"""
        )
        assertEquals(1, cItems.size)
        assertEquals("299792458 m/s", cItems[0].displayValueAndUnit)
        assertEquals("1 c0 velocidad de la luz m/s", cItems[0].searchHaystack)

        // Build deeply nested slot JSON (depth 60) and confirm SlotNode.fromJson caps depth safely
        var nested = """{"slotId":60,"nodes":[{"kind":"text","text":"1","italic":false}]}"""
        for (i in 59 downTo 0) {
            nested = """{"slotId":$i,"nodes":[{"kind":"abs","body":$nested}]}"""
        }
        val parsedRoot = SlotNode.fromJson(org.json.JSONObject(nested))
        var depth = 0
        var cur: SlotNode? = parsedRoot
        while (cur != null && cur.nodes.isNotEmpty()) {
            val n = cur.nodes[0]
            if (n is MathNode.Abs) {
                depth += 1
                cur = n.body
            } else {
                break
            }
        }
        assertTrue("expected depth cap <= 48, got $depth", depth <= 48)
    }
}
