package com.calcular.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ThemeTest {

    @Test
    fun appThemeDefinesAllExpectedEntriesAndUniqueKeys() {
        val entries = AppTheme.entries
        assertEquals(4, entries.size)
        assertEquals(
            listOf(AppTheme.DARK_PURPLE, AppTheme.AMOLED, AppTheme.LIGHT, AppTheme.DYNAMIC),
            entries
        )

        val keys = entries.map { it.key }
        assertEquals(listOf("dark_purple", "amoled", "light", "dynamic"), keys)
        assertEquals(keys.size, keys.toSet().size)

        val labels = entries.map { it.labelEs }
        assertEquals(listOf("Oscuro", "AMOLED", "Claro", "Dinámico"), labels)
        assertTrue(labels.all { it.isNotBlank() })
    }

    @Test
    fun appThemeFromKeyRoundTripsAndFallsBackToDarkPurple() {
        for (theme in AppTheme.entries) {
            assertEquals(theme, AppTheme.fromKey(theme.key))
        }

        assertEquals(AppTheme.DARK_PURPLE, AppTheme.fromKey(null))
        assertEquals(AppTheme.DARK_PURPLE, AppTheme.fromKey(""))
        assertEquals(AppTheme.DARK_PURPLE, AppTheme.fromKey("unknown_theme"))
        assertEquals(AppTheme.DARK_PURPLE, AppTheme.fromKey("AMOLED"))
    }

    @Test
    fun themeWithAlphaMasksAndClampsAlphaChannel() {
        val base = 0xFF123456.toInt()
        assertEquals(0x80123456.toInt(), Theme.withAlpha(base, 0x80))
        assertEquals(0x00123456, Theme.withAlpha(base, -10))
        assertEquals(0xFF123456.toInt(), Theme.withAlpha(base, 300))
    }

    @Test
    fun hapticStrengthFromKeyRoundTripsAndFallsBackToMedium() {
        for (s in HapticStrength.entries) {
            assertEquals(s, HapticStrength.fromKey(s.key))
        }
        assertEquals(HapticStrength.MEDIUM, HapticStrength.fromKey(null))
        assertEquals(HapticStrength.MEDIUM, HapticStrength.fromKey(""))
        assertEquals(HapticStrength.MEDIUM, HapticStrength.fromKey("invalid"))
    }

    @Test
    fun formatGroupedNumberStringGroupsFromFourDigitsWithoutTouchingFractions() {
        assertEquals("999", Theme.formatGroupedNumberString("999", enabled = true))
        assertEquals("1\u2009234", Theme.formatGroupedNumberString("1234", enabled = true))
        assertEquals("12\u2009345", Theme.formatGroupedNumberString("12345", enabled = true))
        assertEquals("1\u2009234\u2009567", Theme.formatGroupedNumberString("1234567", enabled = true))
        assertEquals("1\u2009234.5678", Theme.formatGroupedNumberString("1234.5678", enabled = true))
        assertEquals("1\u2009234,5678", Theme.formatGroupedNumberString("1234,5678", enabled = true))
        assertEquals("-12\u2009345", Theme.formatGroupedNumberString("-12345", enabled = true))
        assertEquals("1234567", Theme.formatGroupedNumberString("1234567", enabled = false))
    }

    @Test
    fun defaultDarkCmplxColorsUseSapphireBlue() {
        assertEquals(0xFF7AA2F7.toInt(), Theme.CMPLX_CYAN)
        assertEquals(0xFF15203B.toInt(), Theme.CMPLX_BG)
        assertEquals(0x777AA2F7, Theme.CMPLX_BORDER)
    }

    @Test
    fun hapticSpecScalesAcrossStrengthsAndTiers() {
        for (tier in 0..2) {
            val light = Theme.hapticSpec(HapticStrength.LIGHT, tier)
            val medium = Theme.hapticSpec(HapticStrength.MEDIUM, tier)
            val strong = Theme.hapticSpec(HapticStrength.STRONG, tier)
            assertTrue(light.durationMs < medium.durationMs && medium.durationMs < strong.durationMs)
            assertTrue(light.noAmpDurationMs < medium.noAmpDurationMs && medium.noAmpDurationMs < strong.noAmpDurationMs)
            assertTrue(light.amplitude <= medium.amplitude && medium.amplitude <= strong.amplitude)
            assertTrue(light.primitiveScale < medium.primitiveScale && medium.primitiveScale < strong.primitiveScale)
            for (spec in listOf(light, medium, strong)) {
                assertTrue(spec.amplitude in 1..255)
                assertTrue(spec.primitiveScale in 0.1f..1.0f)
            }
        }
        for (strength in HapticStrength.entries) {
            val tick = Theme.hapticSpec(strength, 0)
            val tap = Theme.hapticSpec(strength, 1)
            val longPress = Theme.hapticSpec(strength, 2)
            assertTrue(tick.durationMs < tap.durationMs && tap.durationMs < longPress.durationMs)
            assertTrue(tick.amplitude <= tap.amplitude && tap.amplitude <= longPress.amplitude)
            assertTrue(tick.primitiveScale <= tap.primitiveScale && tap.primitiveScale <= longPress.primitiveScale)
        }
    }
}
