# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/).

## [3.2.0]

### Precisión matemática y correcciones
- 40 constantes físicas actualizadas a valores **SI 2019 / CODATA 2018–2022** servidas desde Rust como fuente única (`get_constants`), respetando el separador decimal activo.
- Corrección del modo **ENG**: ya no muestra `×10⁰` cuando el exponente es 0 y evita desbordamientos/subdesbordamientos cerca de `10^±308` y en subnormales.
- Integrales numéricas migradas a cuadratura adaptativa **Gauss-Kronrod G7-K15** (converge en singularidades en extremos, rechaza divergentes y añade presupuesto/cancelación).
- `gamma` en escala logarítmica para evitar desbordamiento prematuro (`142.5!`..`170.5!`), reducción exacta de ángulos en `Deg`/`Gra` (`sin(360000000°) = 0`, precisión en ángulos muy pequeños) y propagación de variables `y, z, w` en derivadas/integrales dentro de sistemas.
- Correcciones de interfaz en historial (oculta el área de scroll vacía, añade desplazamiento horizontal para expresiones largas y respeta `preferDecimals` en ecuaciones) y en píldora `+ Ec.` deshabilitada.

### Nuevas funciones científicas y edición 2D
- Teclado limpio sin tecla `SHIFT`: su hueco `[0,0]` pasa a **`Σ□`** (deslizar o mantener pulsado → **`Π□`**), y la píldora `hyp` se amplía a **`f(x)`**.
- Panel flotante `f(x)` con hiperbólicas, valor absoluto `|□|`, `mod`, `nCr`, `nPr`, utilidades `CMPLX` (`arg`, `conj`, `Re`, `Im`, formato polar `r∠θ`) y nueva hoja nativa de **gráfica y tabla `f(x)`** con pan/zoom en Canvas.
- Soporte completo de las nuevas operaciones en AST, evaluador, exportación LaTeX/Typst y pegado.
- Renderizado 2D mejorado: `Σ`, `Π`, `|...|`, paréntesis autoescalables con cierre fantasma y resaltado de pareja junto al cursor, cotas sin solapes en integrales/raíces y `hitTest` más preciso.

### Sistemas, persistencia y personalización
- Sistemas resueltos guardados en el historial (`HistoryKind::System`), botones **`→ Ans`** en cada solución y eliminación del botón `Salir` duplicado en la tira de utilidades.
- Persistencia completa de sesión: expresión actual, cursor, variables `A–F, X, Y, M`, `Ans` y sistema activo restaurados tras rotación o cierre de proceso.
- 4 temas dinámicos (`Oscuro`, `AMOLED`, `Claro` y `Dinámico` Material You en Android 12+), interruptor de vibración háptica, modo horizontal/tablets sin bloqueo vertical y alturas de hojas adaptativas a la ventana.

### Rendimiento, arquitectura y CI
- Ejecución asíncrona en hilo worker con cancelación atómica JNI (`nativeCancel`) y presupuestos en los solvers numéricos.
- Actualizaciones incrementales de historial (`historyUnchanged`), parpadeo del cursor ligado al ciclo de vida (sin `ValueAnimator` infinito a 120 Hz), motor de layout compartido para `MiniMathView` y tutorial acelerado por hardware (`Path.FillType.EVEN_ODD`).
- `solver.rs` modularizado en `solver/{mod,rat,poly,numeric,systems}.rs`, limpieza de código legado sin uso, versión dinámica en «Acerca de», guarda `destroyed` en `RustEngine`.
- Gradle Wrapper 8.9, R8 en release (`proguard-rules.pro` preservando símbolos JNI), detección multi-OS y soporte opcional `--with-x86_64` para emuladores, workflow de CI en push/PR y tests unitarios JVM/Rust.

## [3.1.1]

- Copiar en **LaTeX** y **Typst** ahora incluye la **fórmula completa junto al resultado**: en cálculos normales (`expresión = resultado`), en ecuaciones y sistemas en formato multilínea (`\begin{aligned}` / `\begin{cases}` en LaTeX y `\` / `cases(...)` en Typst) y en el **historial** manteniendo pulsado el botón `Copiar`.
- Normalización automática a punto decimal (`.`) al exportar en LaTeX y Typst para evitar errores de sintaxis en `frac(...)` o `cases(...)` cuando la coma decimal está activa en Ajustes.
- Vista previa ampliada en el selector «Copiar como…» y textos actualizados (`Texto normal` mantiene solo el resultado).

## [3.1.0]

- Versión inicial publicada del proyecto: motor matemático en Rust y interfaz nativa en Kotlin.
- Resolutor de ecuaciones y sistemas, pegado/copia en texto, LaTeX y Typst, tutorial de gestos.
