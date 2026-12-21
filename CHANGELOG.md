# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/).

## [3.1.1]

- Copiar en **LaTeX** y **Typst** ahora incluye la **fórmula completa junto al resultado**: en cálculos normales (`expresión = resultado`), en ecuaciones y sistemas en formato multilínea (`\begin{aligned}` / `\begin{cases}` en LaTeX y `\` / `cases(...)` en Typst) y en el **historial** manteniendo pulsado el botón `Copiar`.
- Normalización automática a punto decimal (`.`) al exportar en LaTeX y Typst para evitar errores de sintaxis en `frac(...)` o `cases(...)` cuando la coma decimal está activa en Ajustes.
- Vista previa ampliada en el selector «Copiar como…» y textos actualizados (`Texto normal` mantiene solo el resultado).

## [3.1.0]

- Versión inicial publicada del proyecto: motor matemático en Rust y interfaz nativa en Kotlin.
- Resolutor de ecuaciones y sistemas, pegado/copia en texto, LaTeX y Typst, tutorial de gestos.
