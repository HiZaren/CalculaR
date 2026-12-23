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
}
