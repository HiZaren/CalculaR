# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/).

## [3.3.3]

### Correcciones y robustez del motor Rust
- **Aritmética compleja, dominio real y resolutores**: reforzadas las comprobaciones de dominio real en modo `COMP`, el seguimiento de cancelación por época en JNI, los resolutores polinómicos/numéricos/de sistemas con estado tipado (`EquationStatus`) y un límite de profundidad del AST (48) junto a parsers de pegado/formato más seguros.
- **Lógica centralizada en Rust**: migrados al motor nativo el cálculo completo de gráficas/tablas (límites por expresión, extremos locales, corte con el eje Y y cortes de discontinuidad `breakBefore`), el arranque único (`bootstrap`), la elisión de deltas en variables/sistemas, la exportación perezosa de copiado (`export_copy`), el sandbox aislado del tutorial y los mensajes de acción.

### Rendimiento, ligereza y limpieza
- **APK más ligero y binario nativo optimizado**: activados `strip = true`, `--gc-sections` e `--icf=safe` en las librerías JNI, ajustadas las reglas de ProGuard/R8 y consolidadas las fuentes (eliminadas las variantes redundantes `JetBrainsMono-Regular` y `PlusJakartaSans-Medium`).
- **Menor consumo de RAM y asignaciones por fotograma**: pool compartido de `Paint` en el teclado (`KeypadPaintPool`), reutilización de filas en tablas de valores, `FontMetrics` reutilizables en renderizado matemático, tema diferido en hojas cerradas (`BaseBottomSheet`), caché de `VibrationEffect` (manteniendo `USAGE_MEDIA`), animación de gestos del tutorial solo cuando aplica, escáner de pegado en una sola pasada, buffer MUTF-8 reutilizable en JNI y `UserVars` indexado por array.
- **Limpieza general y CI**: retirado código muerto y recursos sin uso en Rust y Kotlin, y endurecido el flujo de release firmado y verificación SHA-256.

## [3.3.2]

- **Potencias racionales con denominador impar**: ecuaciones como `x^(2/3) = 1` devuelven ahora ambas soluciones reales (`x = -1` y `x = 1`), conservando la rama compleja en modo `CMPLX` (p. ej. `(-1)^(3/2) = -i`).
- **Gráficas de ecuaciones como rectas solución**: al graficar una ecuación (`x^2 = 1`, `x^(2/3) = 1`, etc.), la app resuelve la ecuación y dibuja rectas verticales en cada solución real (estilo Desmos/GeoGebra) con etiquetas escalonadas, puntos dorados sobre el eje X, auto-encuadre, imán en modo `Trazar` y aviso cuando no hay soluciones reales, manteniendo la tabla de 3 columnas (`x | LHS | RHS`) resaltando las filas coincidentes y la curva única para `y = f(x)`.
- **Ajuste «Raíces en el denominador»**: nueva opción persistente en Ajustes (desactivada por defecto) para simplificar fracciones radicales puras dejando la raíz en el denominador (p. ej. `400/√3` o `5/(3√2)`), actualizando en vivo pantalla, historial, variables, exportaciones y etiquetas de soluciones.
- **Copiado en Typst y pegado de texto normal**: corregido el espaciado entre coeficientes y raíces al copiar en Typst (`frac(400 sqrt(3), 3)`) y el pegado de resultados en texto plano (`400√3/3`, `√x`, exponentes de varios dígitos como `1×10^-12`, notación sexagesimal y sistemas multilínea en Typst).

## [3.3.1]

- **Vibración háptica fiable en Android 7–16**: uso explícito de `VibrationAttributes.USAGE_MEDIA` (Android 13+) y `AudioAttributes.USAGE_MEDIA` (Android 7–12) para evitar que pulsos cortos se silencien cuando la respuesta táctil del sistema está desactivada o el móvil está en silencio; primitivas HD (`PRIMITIVE_CLICK` / `PRIMITIVE_TICK`) en Android 12+, pulsos `createOneShot` calibrados, fallback a `VIBRATOR_SERVICE` y vista previa única al elegir `Suave | Media | Fuerte`.
- **Limpieza de Ajustes**: eliminado el ajuste «Mantener pantalla encendida» y corregido el espaciado inferior de la fila «Vibración háptica» al ocultar el selector de intensidad.
- **Tutorial interactivo renovado (5 pasos en vivo)**: indicaciones animadas de gesto (`↑` y toque), guía que pasa a confirmación con háptica al completar cada acción (deslizar ↑ en `√□`, demo en vivo de `√2` con `S⇔D`, activación real de `STO →` iluminando las teclas doradas `→A…→x`, apertura del panel `f(x)` y cambio rápido `COMP`/`DEG`), restaurando íntegramente sesión, historial y modos al terminar o saltar.

## [3.3.0]

### Cálculo simbólico exacto y FACT
- Evaluación simbólica exacta por defecto (estilo ClassWiz): fracciones irreducibles (`p/q`), radicales cuadráticos simplificados, racionalizados y desanidados cuando aplica (`k√r/q`, `(a + b√r)/q`), múltiplos exactos de `π` y valores trigonométricos e inversos notables en `Deg`, `Rad` y `Gra`.
- Soporte exacto en modo `CMPLX` (`a+bi`, `e^(iπq)` y forma polar `r∠θ` exacta), manteniendo decimal en logaritmos, raíces no cuadráticas, sumas simbólicas mixtas, radicales anidados no simplificables y fracciones grandes; `Fix_n`/`Sci_n` se respetan en enteros.
- Separación entre `r∠θ` y `S⇔D` en `CMPLX`: tocar `r∠θ` alterna rectangular/polar y deslizar arriba, mantener pulsado o usar `SHIFT + toque` en `r∠θ` alterna exacto/decimal (`S⇔D`) sin alterar el valor numérico de `Ans` ni las gráficas.
- Factorización en números primos (**`FACT`**) desde el panel `f(x)` con detección de primos y deshacer (**`↶`**) deslizando hacia arriba en `AC` (sin sobrescribir el snapshot con doble `AC`, compatible con `DEL`, pegado y Sistemas).

### Variables rápidas, modo STO e historial
- Acceso rápido a variables con `SHIFT`/deslizar/mantener pulsado en teclas numéricas (`7→A`, `8→B`, `9→C`, `4→D`, `5→E`, `6→F`, `1→y`) y memoria acumulada `M+`/`M−` en `+`/`−`.
- Nuevo **modo `STO →`** deslizando arriba o manteniendo pulsado `Variables`: las 8 teclas objetivo pasan a dorado `→A…→F, →y, →x` para guardar con un toque (tocar fuera cancela y consume el gesto).
- El chip **`M`** de la barra superior inserta `M` directamente al tocarlo (mantener pulsado abre el panel de Variables) y se retiran los botones redundantes `M+`/`M−` de la hoja de Variables.
- Guardado directo de raíces de ecuaciones y sistemas en variables (`A–F, x, y`) manteniendo pulsado **`→ Ans`** (conservando el valor exacto si existe).
- Inserción no destructiva de resultados desde el historial (**`Insertar`** / **`+`**) en la expresión actual sin borrar lo escrito.

### Gráficas, interfaz, háptica y ajustes
- Nuevo modo **`Trazar`** en gráficas `f(x)` con retícula discontinua, lectura `(x, f(x))` e imán con háptica a raíces, intersección con el eje Y y extremos locales.
- Separador visual de millares desde **4 cifras** (configurable en Ajustes, activado por defecto) sin alterar el AST, cursor ni copiado en Texto/LaTeX/Typst.
- Color **azul zafiro** para el modo complejo en temas oscuros (`Oscuro`, `AMOLED` y `Dinámico` oscuro), tecla `x` con estilo neutro y eliminación del contador numérico sobre el icono del historial.
- Vibración háptica real mediante `Vibrator`/`VibratorManager` (permiso `VIBRATE`) con selector de intensidad (**`Suave | Media | Fuerte`**), nueva opción **«Mantener pantalla encendida»** y tutorial interactivo de 5 pasos actualizado.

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
