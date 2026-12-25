# CalculaR

**La potencia de una calculadora científica, con la comodidad de una pantalla táctil.**
CalculaR es una calculadora científica para Android que aprovecha los gestos y la capacidad de un móvil moderno: escribes las matemáticas como en el papel, resuelves ecuaciones y sistemas de ecuaciones directamente, exploras funciones con gráfica y tabla de valores, y copias el resultado en **LaTeX** o **Typst** para tus apuntes, trabajos o artículos.

100 % sin conexión · sin anuncios · sin permisos de Android · software libre (GPL v3).

> [!NOTE]
> Proyecto personal desarrollado con ayuda de inteligencia artificial, sin afiliación oficial con el autor de Schulrechner y distribuido tal cual, **sin garantía**.

## Por qué CalculaR

- **Escribe como en la calculadora.** Pantalla matemática 2D: fracciones, raíces, potencias, integrales, derivadas, sumatorios (`Σ`), productorios (`Π`), valor absoluto (`|x|`), paréntesis autoescalables y resaltado de pares. Toca o arrastra el cursor directamente sobre la expresión.
- **Gestos directos, sin tecla `SHIFT`.** Desliza hacia arriba sobre una tecla (o mantén pulsado) para acceder a su segunda función, con `Σ□` / `Π□` directamente en el teclado y un menú flotante `f(x)` para funciones avanzadas. Un tutorial interactivo te lo enseña la primera vez (repetible en **Ajustes → Tutorial interactivo de gestos**).
- **Resuelve ecuaciones.** Pulsa `x` e `=`: soluciones exactas hasta grado 4 (con radicales y raíces complejas en modo `CMPLX`) y resolución numérica para el resto.
- **Resuelve sistemas de ecuaciones.** De 2 a 4 ecuaciones, en cualquier orden: lineales (exactos o numéricos) y no lineales de 2 variables, con guardado en historial y botones `→ Ans` directos en cada solución.
- **Álgebra, combinatoria y números complejos.** Incluye `Σ`, `Π`, `|x|`, resto (`mod`), combinaciones (`nCr`), permutaciones (`nPr`), funciones hiperbólicas y cálculos complejos en forma imaginaria (`a+bi`) y polar (`r∠θ`, p. ej. `5∠30 + 2∠-45`) con `arg`, `conj`, `Re` e `Im`.
- **Tabla de valores y gráfica interactiva `f(x)`.** Visualiza expresiones o ecuaciones de `x` con gráfica 2D táctil (desplazamiento, zoom con pellizco y detección de raíces) junto a una tabla configurable (`Inicio`, `Fin`, `Paso`).
- **Copia tus cálculos donde los necesites.** Resultado como texto normal, **LaTeX** o **Typst**, y pega expresiones o sistemas escritos en cualquiera de esos formatos.
- **Herramientas científicas.** 40 constantes físicas actualizadas (SI 2019 / CODATA) con búsqueda instantánea, variables, vista previa en vivo e historial visual (incluyendo sistemas resueltos).
- **Temas, modo horizontal y persistencia.** Cuatro temas (**Oscuro**, **AMOLED**, **Claro** y **Dinámico** con Material You en Android 12+), opción de vibración háptica, diseño adaptable para modo horizontal/tablets y persistencia completa de sesión y variables al cerrar la app.
- **Redondeo a tu gusto.** Automático (`Norm_2`), Científico (`Norm_1`) o Fijo (`Fix_0`–`Fix_9`), además de formato de ingeniería (`ENG`).

## Instalación

1. Descarga el último APK desde [Releases](https://github.com/HiZaren/CalculaR/releases/latest).
2. Ábrelo en tu móvil (puede que tengas que permitir instalar apps de esta fuente).
3. Opcional: comprueba la integridad con el SHA-256 publicado en cada release.

Los APK de release requieren Android con arquitectura ARM (`arm64-v8a` o `armeabi-v7a`). Para pruebas en emuladores `x86_64`, consulta la sección de compilación más abajo.

## Cómo se usa

### Resolver una ecuación
Escribe `x^2 - 5x + 6 = 0` usando la tecla `x` y deslizando hacia arriba (o manteniendo pulsado) en `=` para insertar `= ec.`, y obtén `x = 2` y `x = 3`.

### Resolver un sistema
Introduce las ecuaciones en cualquier orden, por ejemplo:

```text
2x + y = 5
x - y = 1
```

y obtén `x = 2`, `y = 1`. Puedes enviar cualquier solución a `Ans` con un toque (`→ Ans`) y volver a recuperar el sistema resuelto desde el **Historial**. También puedes **pegar** un sistema ya escrito en LaTeX (`\begin{cases} ... \end{cases}`), en Typst (`cases(...)`) o en varias líneas con `=`.

### Números complejos y forma polar (`r∠θ`)
Al activar el modo `CMPLX`, la fila superior del teclado científico se adapta automáticamente con acento cian:
- **`i / ∠`** (arriba a la izquierda): toque para `i`, deslizamiento hacia arriba o pulsación larga para el operador polar `∠`. Admite expresiones mixtas estilo Casio usando la unidad angular activa (`DEG`/`RAD`/`GRA`), como `(3 + 4i) + 5∠30`, `5∠-90` o `2 × 5∠45°`, y también pegado en texto (`5∠30°`), LaTeX (`\angle`) o Typst (`angle`).
- **`arg / conj`** y **`Re / Im`** en acceso directo.
- **`( / |□|`**: desliza hacia arriba en `(` para calcular el módulo `|□|`.
- **Conmutador `r∠θ` en el resultado:** en modo `CMPLX`, el botón izquierdo del resultado (antes `S⇔D`) pasa a ser `r∠θ` y alterna en 2 estados entre la forma imaginaria `a+bi` (respetando tu preferencia de fracción/decimal en Ajustes) y la forma polar `r∠θ`.

### Menú `f(x)`, combinatoria y gráfica/tabla
Pulsa la píldora `f(x)` sobre el teclado para acceder sin duplicados a:
- **En `COMP`:** hiperbólicas (`sinh`, `cosh`, `tanh` e inversas), `nCr`, `nPr` y **Gráfica / Tabla `f(x)`**. En el teclado principal tienes `Σ□/Π□`, `∫□/d/dx` y `|□|/mod`.
- **En `CMPLX`:** además de hiperbólicas, combinatoria y gráfica, recupera las funciones desplazadas del teclado (`Σ□`, `Π□`, `∫□`, `d/dx`, `%` y `mod`).

### Copiar a LaTeX o Typst
- **Toque rápido** sobre el resultado (o en `Copiar` del historial): copia solo el resultado en texto plano.
- **Pulsación larga**: elige **Texto normal** (solo resultado), **LaTeX** o **Typst** (fórmula completa + resultado, en formato multilínea para ecuaciones y sistemas).

Por ejemplo, una fracción se copia como `\frac{a}{b}` en LaTeX y como `frac(a, b)` en Typst, listo para pegar en tu documento.

### Pegar expresiones
Usa el botón **Pegar** de la barra superior o una pulsación larga sobre la pantalla.

### Temas, modo horizontal y persistencia
Desde **Ajustes** puedes elegir entre los temas **Oscuro**, **AMOLED**, **Claro** y **Dinámico** (Material You en Android 12+), activar o desactivar la **vibración háptica**, ajustar el redondeo y el separador decimal, o repetir el tutorial de gestos. Al girar el dispositivo o usar pantalla dividida/tablet, la pantalla matemática y el teclado se reorganizan automáticamente en paralelo. La sesión completa (expresión, cursor, historial, sistema activo y variables) se guarda automáticamente al salir.

## Origen y atribución (Schulrechner)

CalculaR parte de la idea, experiencia y flujo de calculadora escolar de **[Schulrechner](https://github.com/CardiJey/schulrechner)** (`io.cardijey.schulrechner` en [F-Droid](https://f-droid.org/packages/io.cardijey.schulrechner/)), creado por **Joris Yidong Scholl** y publicado bajo licencia **GNU GPL v3.0**.

La aplicación original está construida con tecnologías web (HTML/CSS/JS + Cordova + `math.js`). En CalculaR se ha reescrito completamente para Android con un motor nativo en **Rust** (vía JNI, sin crates externos) y una interfaz nativa en **Kotlin** (sin WebView, sin AndroidX y sin Compose), añadiendo funciones de resolución algebraica y numérica, sistemas táctiles, gráficas/tablas nativas, soporte de LaTeX/Typst y gestos. Al tratarse de un proyecto derivado/inspirado en un software GPL-3.0, CalculaR mantiene la misma licencia **GNU GPL v3.0**.

## Para desarrolladores

### Arquitectura

```text
CalculaR/
├── rust_core/                 # Motor matemático en Rust (0 dependencias externas, JNI)
│   └── src/
│       ├── ast.rs, eval.rs    # AST 2D, integrador adaptativo y evaluador complejo/real
│       ├── constants.rs       # 40 constantes físicas SI 2019 / CODATA
│       ├── solver/            # Ecuaciones exactas/numéricas y sistemas lineales/no lineales
│       │   ├── mod.rs, rat.rs
│       │   ├── poly.rs, numeric.rs
│       │   └── systems.rs
│       ├── paste.rs           # Parser para texto plano, LaTeX y Typst
│       ├── format.rs          # Salida 2D, ENG, polar, texto plano, LaTeX y Typst
│       ├── engine.rs          # Estado, historial, tablas, persistencia y comandos
│       └── jni_bridge.rs      # Puente JNI seguro con cancelación cooperativa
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
git tag v3.3.0 && git push origin v3.3.0
```

> No incluyas archivos `.jks`, `.keystore`, `keystore.properties` ni contraseñas reales en el repositorio.

## Licencia

- Código fuente de **CalculaR**: **GNU General Public License v3.0 (or later)** — consulta [LICENSE](LICENSE) y [NOTICE](NOTICE).
- Proyecto original **Schulrechner**: Copyright (C) 2026 Joris Yidong Scholl — **GNU GPL v3.0**.
- Fuentes incluidas (`JetBrains Mono` y `Plus Jakarta Sans`): **SIL Open Font License 1.1** — consulta [NOTICE](NOTICE).
