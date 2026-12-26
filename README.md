# CalculaR

**La potencia de una calculadora científica, con la comodidad de una pantalla táctil.**
CalculaR es una calculadora científica para Android que aprovecha los gestos y la capacidad de un móvil moderno: escribes las matemáticas como en el papel, obtienes **cálculo simbólico exacto** por defecto, resuelves ecuaciones y sistemas directamente, exploras funciones con gráfica y tabla de valores, y copias el resultado en **LaTeX** o **Typst** para tus apuntes, trabajos o artículos.

CalculaR nació porque no encontré ninguna calculadora para Android que satisficiera mis necesidades y que, a la vez, fuera cómoda de utilizar y no un suplicio. Lo más parecido que encontré a lo que quería fue **[Schulrechner](https://github.com/CardiJey/schulrechner)**, pero quería ir un paso más allá.

100 % sin conexión · sin anuncios · sin acceso a red (solo permiso `VIBRATE` para respuesta háptica) · software libre (GPL v3).

> [!NOTE]
> Proyecto personal desarrollado con ayuda de inteligencia artificial, sin afiliación oficial con el autor de Schulrechner y distribuido tal cual, **sin garantía**.

## Capturas

<table>
  <tr>
    <td align="center"><img src="docs/screenshots/01-calculo-exacto.jpg" width="230" alt="Cálculo 2D y resultados exactos" /><br /><sub><em>Cálculo 2D y resultados exactos</em></sub></td>
    <td align="center"><img src="docs/screenshots/02-cambio-decimal.jpg" width="230" alt="Cambio instantáneo exacto/decimal (S⇔D)" /><br /><sub><em>Cambio instantáneo exacto/decimal (<code>S⇔D</code>)</em></sub></td>
    <td align="center"><img src="docs/screenshots/03-ecuaciones.jpg" width="230" alt="Resolución de ecuaciones con raíces exactas" /><br /><sub><em>Resolución de ecuaciones con raíces exactas</em></sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/04-sistemas.jpg" width="230" alt="Sistemas de ecuaciones táctiles" /><br /><sub><em>Sistemas de ecuaciones táctiles</em></sub></td>
    <td align="center"><img src="docs/screenshots/05-grafica-trazar.jpg" width="230" alt="Gráfica interactiva y modo Trazar" /><br /><sub><em>Gráfica interactiva y modo <code>Trazar</code></em></sub></td>
    <td align="center"><img src="docs/screenshots/06-complejos-polar.jpg" width="230" alt="Modo complejos (CMPLX) y forma polar r∠θ" /><br /><sub><em>Modo complejos (<code>CMPLX</code>) y forma polar <code>r∠θ</code></em></sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/07-copiar-latex-typst.jpg" width="230" alt="Exportación a LaTeX y Typst" /><br /><sub><em>Exportación a LaTeX y Typst</em></sub></td>
    <td align="center"><img src="docs/screenshots/08-historial.jpg" width="230" alt="Historial visual con inserción rápida" /><br /><sub><em>Historial visual con inserción rápida</em></sub></td>
    <td align="center"><img src="docs/screenshots/09-tema-claro.jpg" width="230" alt="Tema Claro y separador de millares" /><br /><sub><em>Tema Claro y separador de millares</em></sub></td>
  </tr>
</table>

## Características principales

- **Cálculo simbólico exacto por defecto (estilo ClassWiz).** Fracciones irreducibles, radicales cuadráticos simplificados, racionalizados y desanidados, múltiplos exactos de `π` y ángulos trigonométricos notables en `Deg`, `Rad` y `Gra` —tanto en `COMP` como en `CMPLX` (`a+bi`, `e^(iπq)` y forma polar `r∠θ` exacta)—, con cambio inmediato a decimal (`S⇔D`) y factorización en números primos (`FACT`).
- **Escribe como en el papel.** Pantalla matemática 2D: fracciones, raíces, potencias, integrales, derivadas, sumatorios (`Σ`), productorios (`Π`), valor absoluto (`|x|`), paréntesis autoescalables con resaltado de pares, separador visual de millares desde 4 cifras y deshacer (`↶`) deslizando arriba en `AC`. Toca o arrastra el cursor directamente sobre la expresión.
- **Gestos directos, variables rápidas y modo `STO →`.** Sin tecla `SHIFT`: desliza hacia arriba sobre una tecla (o mantén pulsado) para su segunda función, introduce variables rápidas desde el teclado numérico (`7→A`…`6→F`, `1→y`) o acumula en memoria (`M+`/`M−` en `+`/`−`). Desliza en `Variables` para activar **`STO →`** y guardar con un toque. Incluye un tutorial interactivo en vivo de 5 pasos con indicaciones guiadas (repetible en **Ajustes → Tutorial interactivo de gestos**).
- **Resuelve ecuaciones.** Pulsa `x` y desliza en `=` (`= ec.`): soluciones exactas hasta grado 4 (con radicales y raíces complejas en modo `CMPLX`) y resolución numérica para el resto, con botones `→ Ans` (mantén pulsado para guardar la raíz en cualquier variable `A–F, x, y` conservando el valor exacto).
- **Resuelve sistemas de ecuaciones.** De 2 a 4 ecuaciones, en cualquier orden y sin teclado del sistema: lineales (exactos o numéricos) y no lineales de 2 variables, con guardado en historial y `→ Ans` (o pulsación larga para guardar en una variable) en cada solución.
- **Álgebra, combinatoria y números complejos.** Incluye `Σ`, `Π`, `|x|`, resto (`mod`), combinaciones (`nCr`), permutaciones (`nPr`), factorización en primos (`FACT`), funciones hiperbólicas y cálculos complejos en forma rectangular (`a+bi`) y polar (`r∠θ`, p. ej. `2∠60` o `5∠30 + 2∠-45`) con `arg`, `conj`, `Re` e `Im`.
- **Gráfica interactiva con modo `Trazar` y tabla de valores `f(x)`.** Visualiza expresiones o ecuaciones de `x` con gráfica 2D táctil (desplazamiento, zoom con pellizco, detección de raíces y modo **`Trazar`** con retícula discontinua, lectura `(x, f(x))` e imán con háptica a raíces, corte con el eje Y y extremos locales) junto a una tabla configurable (`Inicio`, `Fin`, `Paso`).
- **Copia y pega en Texto, LaTeX o Typst.** Copia el resultado en texto normal o la fórmula completa + resultado en **LaTeX** o **Typst**, y pega expresiones o sistemas escritos en cualquiera de esos formatos.
- **Historial visual y constantes físicas.** 40 constantes físicas actualizadas (SI 2019 / CODATA) con búsqueda instantánea, acceso directo al chip `M` en la barra superior, vista previa en vivo e historial visual (incluyendo sistemas resueltos) con botón **`Insertar` / `+`** para reutilizar un resultado sin borrar la expresión actual.
- **Temas, háptica, modo horizontal y persistencia.** Cuatro temas (**Oscuro**, **AMOLED**, **Claro** y **Dinámico** con Material You en Android 12+), vibración háptica con selector de intensidad (**Suave**, **Media**, **Fuerte**), diseño adaptable para modo horizontal/tablets y persistencia completa de sesión y variables al cerrar la app.
- **Redondeo y formato a tu gusto.** Automático (`Norm_2`), Científico (`Norm_1`) o Fijo (`Fix_0`–`Fix_9`), notación de ingeniería (`ENG`), preferencia decimal/exacta, separador decimal (`.` o `,`) y separador visual de millares.

## Instalación

1. Descarga el último APK desde [Releases](https://github.com/HiZaren/CalculaR/releases/latest).
2. Ábrelo en tu móvil (puede que tengas que permitir instalar apps de esta fuente).
3. Opcional: comprueba la integridad con el SHA-256 publicado en cada release.

Los APK de release requieren **Android 7.0+** (`minSdk 24`) con arquitectura ARM (`arm64-v8a` o `armeabi-v7a`). Para pruebas en emuladores `x86_64`, consulta la sección de compilación más abajo.

## Cómo se usa

### Cálculo exacto, `S⇔D`, `FACT` y deshacer (`↶`)
Por defecto, CalculaR calcula de forma simbólica exacta (por ejemplo `6 / (3 - √3) = 3 + √3`, `sin(60°) = √3/2`, `π/2 + π/3 = 5π/6`). El botón **`S⇔D`** alterna al instante entre la forma exacta y decimal sin alterar el valor exacto almacenado en `Ans`.
- **`FACT` (en el menú `f(x)`):** factoriza números enteros en factores primos e indica si son primos.
- **Deshacer (`↶`):** desliza hacia arriba o mantén pulsado sobre **`AC`** para recuperar la expresión anterior (también funciona tras `DEL`, pegado y en Sistemas).

### Resolver una ecuación
Escribe `x^2 - 5x + 6 = 0` usando la tecla `x` y deslizando hacia arriba (o manteniendo pulsado) en `=` para insertar `= ec.`, y obtén `x = 2` y `x = 3`. Toca `→ Ans` para usar una raíz en el siguiente cálculo, o **mantén pulsado sobre `→ Ans`** para guardarla en cualquier variable (`A–F, x, y`) conservando su valor exacto.

### Resolver un sistema
Introduce las ecuaciones en cualquier orden, por ejemplo:

```text
2x + y = 5
x - y = 1
```

y obtén `x = 2`, `y = 1`. Puedes tocar `→ Ans` en cualquier solución (o **mantener pulsado `→ Ans`** para guardarla en una variable) y volver a recuperar el sistema resuelto desde el **Historial**. También puedes **pegar** un sistema ya escrito en LaTeX (`\begin{cases} ... \end{cases}`), en Typst (`cases(...)`) o en varias líneas con `=`.

### Variables rápidas, modo `STO →` y memoria (`M`)
- **Acceso rápido en el teclado numérico:** desliza hacia arriba (o mantén pulsado) en `7–9` (`A–C`), `4–6` (`D–F`) y `1` (`y`) para insertar variables al instante; en `+` y `−` acumulas en la memoria `M` (`M+`/`M−`).
- **Modo `STO →`:** desliza hacia arriba o mantén pulsado la píldora **`Variables`** para iluminar en dorado las 8 teclas destino (`→A…→F, →y, →x`) y guardar el valor actual con un solo toque (tocar fuera cancela).
- **Chip `M`:** cuando la memoria tiene valor, el chip `M` de la barra superior la inserta directamente al tocarlo y abre el panel de Variables al mantenerlo pulsado.

### Números complejos y forma polar (`r∠θ`)
Al activar el modo `CMPLX`, la fila superior del teclado científico se adapta automáticamente con **acento azul** (azul zafiro en temas oscuros):
- **`i / ∠`** (arriba a la izquierda): toque para `i`, deslizamiento hacia arriba o pulsación larga para el operador polar `∠`. Admite expresiones mixtas estilo Casio usando la unidad angular activa (`DEG`/`RAD`/`GRA`), con resultados exactos como `2∠60° = 1 + √3i`, `e^(iπ/3) = 1/2 + √3/2i`, `1 + i → √2∠45°` o `(3 + 4i) + 5∠30`, y también pegado en texto (`5∠30°`), LaTeX (`\angle`) o Typst (`angle`).
- **`arg / conj`** y **`Re / Im`** en acceso directo.
- **`( / |□|`**: desliza hacia arriba en `(` para calcular el módulo `|□|`.
- **Conmutador dual `r∠θ` / `S⇔D` en el resultado:** en modo `CMPLX`, tocar **`r∠θ`** alterna entre forma rectangular (`a+bi`) y polar (`r∠θ`), mientras que **deslizar hacia arriba o mantener pulsado sobre `r∠θ`** alterna entre exacto y decimal (**`S⇔D`**) de forma independiente.

### Menú `f(x)`, combinatoria, `FACT` y gráfica/tabla
Pulsa la píldora `f(x)` sobre el teclado para acceder sin duplicados a:
- **En `COMP`:** hiperbólicas (`sinh`, `cosh`, `tanh` e inversas), `nCr`, `nPr`, **`FACT`** y **Gráfica / Tabla `f(x)`**. En el teclado principal tienes `Σ□/Π□`, `∫□/d/dx` y `|□|/mod`.
- **En `CMPLX`:** además de hiperbólicas, combinatoria, `FACT` y gráfica, recupera las funciones desplazadas del teclado (`Σ□`, `Π□`, `∫□`, `d/dx`, `%` y `mod`).

Dentro de **Gráfica**, activa el modo **`Trazar`** para explorar la curva con retícula discontinua, lectura `(x, f(x))` e imán con háptica a raíces, intersección con el eje Y y extremos locales.

### Copiar a LaTeX o Typst e historial
- **Toque rápido** sobre el resultado (o en `Copiar` del historial): copia solo el resultado en texto plano.
- **Pulsación larga**: elige **Texto normal** (solo resultado), **LaTeX** o **Typst** (fórmula completa + resultado, en formato multilínea para ecuaciones y sistemas).
- **Reutilizar desde el historial:** además de recuperar una operación completa, usa **`Insertar`** (o **`+`** junto a cada raíz de ecuación o sistema) para insertar ese resultado en la expresión actual sin borrar lo que llevas escrito.

Por ejemplo, una fracción se copia como `\frac{a}{b}` en LaTeX y como `frac(a, b)` en Typst, listo para pegar en tu documento.

### Pegar expresiones
Usa el botón **Pegar** de la barra superior o una pulsación larga sobre la pantalla.

### Temas, ajustes, modo horizontal y persistencia
Desde **Ajustes** puedes elegir entre los temas **Oscuro**, **AMOLED**, **Claro** y **Dinámico** (Material You en Android 12+), activar o desactivar la **vibración háptica** y ajustar su intensidad (**Suave**, **Media**, **Fuerte**), activar el **separador visual de millares** (desde 4 cifras, sin alterar el copiado), ajustar el redondeo y el separador decimal, o repetir el tutorial interactivo de 5 pasos. Al girar el dispositivo o usar pantalla dividida/tablet, la pantalla matemática y el teclado se reorganizan automáticamente en paralelo. La sesión completa (expresión, cursor, historial, sistema activo y variables) se guarda automáticamente al salir.

## Origen y atribución (Schulrechner)

CalculaR parte de la idea, experiencia y flujo de calculadora escolar de **[Schulrechner](https://github.com/CardiJey/schulrechner)** (`io.cardijey.schulrechner` en [F-Droid](https://f-droid.org/packages/io.cardijey.schulrechner/)), creado por **Joris Yidong Scholl** y publicado bajo licencia **GNU GPL v3.0**.

La aplicación original está construida con tecnologías web (HTML/CSS/JS + Cordova + `math.js`). En CalculaR se ha reescrito completamente para Android con un motor nativo en **Rust** (vía JNI, sin crates externos) y una interfaz nativa en **Kotlin** (sin WebView, sin AndroidX y sin Compose), añadiendo funciones de resolución algebraica y numérica, sistemas táctiles, gráficas/tablas nativas, soporte de LaTeX/Typst y gestos. Al tratarse de un proyecto derivado/inspirado en un software GPL-3.0, CalculaR mantiene la misma licencia **GNU GPL v3.0**.

## Para desarrolladores

### Arquitectura

```text
CalculaR/
├── rust_core/                 # Motor matemático en Rust (0 dependencias externas, JNI)
│   └── src/
│       ├── ast.rs, complex.rs, eval.rs # AST 2D, aritmética compleja, integrador Gauss-Kronrod y evaluador
│       ├── exact.rs                    # Cálculo simbólico exacto (fracciones, radicales, π, trig. notables y FACT)
│       ├── constants.rs                # 40 constantes físicas SI 2019 / CODATA
│       ├── solver/                     # Ecuaciones exactas/numéricas y sistemas lineales/no lineales
│       │   ├── mod.rs, rat.rs
│       │   ├── poly.rs, numeric.rs
│       │   └── systems.rs
│       ├── paste.rs                    # Parser para texto plano, LaTeX y Typst
│       ├── format.rs                   # Salida 2D, ENG, polar, texto plano, LaTeX y Typst
│       ├── engine.rs, json.rs          # Estado, historial, tablas, persistencia y JSON sin crates externos
│       └── jni_bridge.rs               # Puente JNI seguro con cancelación cooperativa
├── app/                       # Interfaz nativa en Kotlin (Android SDK puro + stdlib)
│   ├── build.gradle.kts       # Minificación R8 y shrinkResources en release
│   ├── proguard-rules.pro     # Reglas de preservación JNI y vistas
│   └── src/
│       ├── main/
│       │   ├── java/com/calcular/app/
│       │   ├── assets/fonts/  # JetBrains Mono y Plus Jakarta Sans (SIL OFL 1.1)
│       │   └── res/           # Icono adaptativo y recursos mínimos
│       └── test/
│           └── java/com/calcular/app/ # Tests unitarios JVM (JUnit 4)
├── gradlew, gradle/wrapper/   # Gradle Wrapper 8.9
├── scripts/
│   └── build_rust_android.sh  # Compila y hace strip de libcalcular_core.so (Linux y macOS)
└── .github/workflows/
    ├── ci.yml                 # CI en push/PR (clippy, tests Rust, tests JVM y Debug APK)
    └── release.yml            # Release firmado con verificación previa
```

### Compilación desde el código fuente

#### Requisitos

- **Rust** (con `clippy`) y los targets `aarch64-linux-android` y `armv7-linux-androideabi` (y opcionalmente `x86_64-linux-android` para emuladores):
  ```bash
  rustup component add clippy
  rustup target add aarch64-linux-android armv7-linux-androideabi
  ```
- **Android SDK 34** y **Android NDK** (`ANDROID_HOME` o `ANDROID_SDK_ROOT` configurado; opcionalmente `ANDROID_NDK_HOME`). El script detecta automáticamente el toolchain del NDK en Linux (`linux-x86_64`) y macOS (`darwin-arm64` / `darwin-x86_64`).
- **JDK 17+** (no hace falta instalar Gradle globalmente: el proyecto incluye `./gradlew`).

#### Pasos

1. Comprobar lint y tests del motor en Rust:
   ```bash
   cargo clippy --manifest-path rust_core/Cargo.toml --all-targets -- -D warnings
   cargo test --release --manifest-path rust_core/Cargo.toml
   ```
2. Compilar las librerías nativas JNI (`app/src/main/jniLibs/`):
   ```bash
   ./scripts/build_rust_android.sh
   ```
   *(Opcional)* Para incluir también la ABI `x86_64` para emuladores de Android:
   ```bash
   rustup target add x86_64-linux-android
   ./scripts/build_rust_android.sh --with-x86_64
   # También admite --all-abis o BUILD_X86_64=1 ./scripts/build_rust_android.sh
   ```
3. Ejecutar los tests unitarios de Android (JVM) y compilar el APK de depuración:
   ```bash
   ./gradlew testDebugUnitTest assembleDebug
   ```
4. *(Opcional)* Para compilar un APK de **release** (con R8 `isMinifyEnabled` y `isShrinkResources` activados):
   - Copia `keystore.properties.example` a `keystore.properties` (ignorado por Git) y rellena tus propios datos de firma, **o** define las variables de entorno `CALCULAR_KEYSTORE_PATH`, `CALCULAR_KEYSTORE_PASSWORD`, `CALCULAR_KEY_ALIAS` y `CALCULAR_KEY_PASSWORD`.
   - Ejecuta `./gradlew assembleRelease`.
   - Si no se configura firma, `./gradlew assembleRelease` genera un APK sin firmar (`app-release-unsigned.apk`).

#### Integración continua y releases automáticos

- En cada `push` a `main` y cada `pull_request`, el workflow [ci.yml](.github/workflows/ci.yml) ejecuta `cargo clippy`, `cargo test --release`, validación del script de build, `./gradlew testDebugUnitTest` y `./gradlew assembleDebug`.
- Al subir un tag `vX.Y.Z`, el workflow [release.yml](.github/workflows/release.yml) ejecuta `cargo clippy`, los tests de Rust, compila las librerías nativas, ejecuta `./gradlew testDebugUnitTest`, compila y firma el APK de release con los secrets del repositorio (`CALCULAR_KEYSTORE_BASE64`, `CALCULAR_KEYSTORE_PASSWORD`, `CALCULAR_KEY_ALIAS`, `CALCULAR_KEY_PASSWORD`) y publica un Release con el APK, su SHA-256 y las notas de [CHANGELOG.md](CHANGELOG.md).

```bash
git tag v3.3.1 && git push origin v3.3.1
```

> No incluyas archivos `.jks`, `.keystore`, `keystore.properties` ni contraseñas reales en el repositorio.

## Licencia

- Código fuente de **CalculaR**: **GNU General Public License v3.0 (or later)** — consulta [LICENSE](LICENSE) y [NOTICE](NOTICE).
- Proyecto original **Schulrechner**: Copyright (C) 2026 Joris Yidong Scholl — **GNU GPL v3.0**.
- Fuentes incluidas (`JetBrains Mono` y `Plus Jakarta Sans`): **SIL Open Font License 1.1** — consulta [NOTICE](NOTICE).
