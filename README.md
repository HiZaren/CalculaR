# CalculaR

Calculadora científica nativa para Android (`v3.1.1`) con motor matemático en **Rust** e interfaz táctil en **Kotlin**, rápida, 100 % sin conexión y sin permisos.

> [!NOTE]
> **Aviso:** Este es un **proyecto personal** desarrollado **con ayuda de inteligencia artificial (IA)**. No está afiliado oficialmente con el autor de Schulrechner y se distribuye tal cual, **sin garantía**, bajo la licencia **GNU GPL v3.0**.

## Origen y atribución (Schulrechner)

CalculaR parte de la idea, experiencia y flujo de calculadora escolar de **[Schulrechner](https://github.com/CardiJey/schulrechner)** (`io.cardijey.schulrechner` en [F-Droid](https://f-droid.org/packages/io.cardijey.schulrechner/)), creado por **Joris Yidong Scholl** y publicado bajo licencia **GNU GPL v3.0**.

La aplicación original está construida con tecnologías web (HTML/CSS/JS + Cordova + `math.js`). En CalculaR se ha reescrito completamente para Android con un motor nativo en **Rust** (vía JNI, sin crates externos) y una interfaz nativa en **Kotlin** (sin WebView, sin AndroidX y sin Compose), añadiendo funciones de resolución algebraica y numérica, sistemas táctiles, soporte de LaTeX/Typst y gestos. Al tratarse de un proyecto derivado/inspirado en un software GPL-3.0, CalculaR mantiene la misma licencia **GNU GPL v3.0**.

## Características principales

- **Pantalla matemática 2D y cursor táctil:** fracciones, raíces, potencias, superíndices reales en `×10^□`, integrales, derivadas y sumatorios; toca o arrastra el cursor directamente sobre la expresión.
- **Gestos de segunda función + tutorial interactivo:** accede a las funciones secundarias deslizando hacia arriba sobre la tecla, con pulsación larga o mediante `SHIFT`. Incluye un tutorial guiado la primera vez que abres la app (y repetible desde **Ajustes → Tutorial interactivo de gestos**).
- **Resolutor de ecuaciones:** teclas dedicadas para `x` e `=` con resolución exacta hasta grado 4 (incluyendo radicales y raíces complejas en modo COMP) y resolutor numérico (Brent).
- **Sistemas de ecuaciones sin ordenar:** resuelve sistemas de 2 a 4 ecuaciones en cualquier orden directamente en la pantalla de CalculaR, sin abrir el teclado del móvil (lineales exactos/numéricos y no lineales en 2 variables).
- **Pegar y copiar en Texto normal, LaTeX y Typst:** botón **Pegar** en la barra superior y pulsación larga sobre la pantalla para pegar expresiones o sistemas (`\begin{cases}`, `cases(...)`, varias líneas con `=`). Toque rápido en el resultado (o en `Copiar` del historial) para copiar solo el resultado en texto plano, o pulsación larga para elegir **Texto normal** (solo resultado), **LaTeX** o **Typst** (fórmula completa + resultado, en formato multilínea para ecuaciones y sistemas).
- **3 modos de redondeo claros:** **Automático** (`Norm_2`, predeterminado), **Científico** (`Norm_1`) y **Fijo** (`Fix_0`–`Fix_9`), con descripción y ejemplo dinámico adaptado al separador decimal.
- **Herramientas científicas y privacidad:** 40 constantes físicas con búsqueda, variables, funciones hiperbólicas, vista previa en vivo, historial visual y **cero permisos de Android**.

## Arquitectura

```text
CalculaR/
├── rust_core/                 # Motor matemático en Rust (0 dependencias externas, JNI)
│   └── src/
│       ├── ast.rs, eval.rs    # AST 2D y evaluador complejo/real
│       ├── solver.rs          # Ecuaciones exactas/numéricas y sistemas lineales/no lineales
│       ├── paste.rs           # Parser para texto plano, LaTeX y Typst
│       ├── format.rs          # Salida 2D, texto plano, LaTeX y Typst
│       ├── engine.rs          # Estado de la calculadora y comandos
│       └── jni_bridge.rs      # Puente JNI para Android
├── app/                       # Interfaz nativa en Kotlin (Android SDK puro + stdlib)
│   └── src/main/
│       ├── java/com/calcular/app/
│       ├── assets/fonts/      # JetBrains Mono y Plus Jakarta Sans (SIL OFL 1.1)
│       └── res/               # Icono adaptativo y recursos mínimos
└── scripts/
    └── build_rust_android.sh  # Compila y hace strip de libcalcular_core.so (arm64-v8a / armeabi-v7a)
```

## Compilación desde el código fuente

### Requisitos

- **Rust** con los targets `aarch64-linux-android` y `armv7-linux-androideabi`:
  ```bash
  rustup target add aarch64-linux-android armv7-linux-androideabi
  ```
- **Android SDK 34** y **Android NDK** (`ANDROID_HOME` o `ANDROID_SDK_ROOT` configurado; opcionalmente `ANDROID_NDK_HOME`).
- **JDK 17** y **Gradle** (el repositorio usa el espejo de Google Maven y no requiere AndroidX).

### Pasos

1. Ejecutar tests del motor en Rust:
   ```bash
   cargo test --release --manifest-path rust_core/Cargo.toml
   ```
2. Compilar las librerías nativas JNI (`app/src/main/jniLibs/`):
   ```bash
   ./scripts/build_rust_android.sh
   ```
3. Compilar el APK de depuración:
   ```bash
   gradle assembleDebug
   ```
4. *(Opcional)* Para firmar un APK de **release** localmente:
   - Copia `keystore.properties.example` a `keystore.properties` (ignorado por Git) y rellena tus propios datos de firma, **o** define las variables de entorno `CALCULAR_KEYSTORE_PATH`, `CALCULAR_KEYSTORE_PASSWORD`, `CALCULAR_KEY_ALIAS` y `CALCULAR_KEY_PASSWORD`.
   - Ejecuta `gradle assembleRelease`.
   - Si no se configura firma, `gradle assembleRelease` genera un APK sin firmar (`app-release-unsigned.apk`).

### Releases automáticos

Al subir un tag `vX.Y.Z`, el workflow [release.yml](.github/workflows/release.yml) ejecuta los tests, compila Rust y el APK, lo firma con los secrets del repositorio (`CALCULAR_KEYSTORE_BASE64`, `CALCULAR_KEYSTORE_PASSWORD`, `CALCULAR_KEY_ALIAS`, `CALCULAR_KEY_PASSWORD`) y publica un Release con el APK, su SHA-256 y las notas de [CHANGELOG.md](CHANGELOG.md).

```bash
git tag v3.1.1 && git push origin v3.1.1
```

> No incluyas archivos `.jks`, `.keystore`, `keystore.properties` ni contraseñas reales en el repositorio.

## Licencia

- Código fuente de **CalculaR**: **GNU General Public License v3.0 (or later)** — consulta [LICENSE](LICENSE) y [NOTICE](NOTICE).
- Proyecto original **Schulrechner**: Copyright (C) 2026 Joris Yidong Scholl — **GNU GPL v3.0**.
- Fuentes incluidas (`JetBrains Mono` y `Plus Jakarta Sans`): **SIL Open Font License 1.1** — consulta [NOTICE](NOTICE).
