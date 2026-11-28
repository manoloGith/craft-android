# Integrar craft-android en una app

Ejemplo completo: [DexPdfCraft](https://github.com/manoloGith/DexPdfCraft) (`apps/dexpdfcraft`).

## 1. Repositorio

Añade craft-android como submódulo en la raíz del repositorio de la app:

```bash
git submodule add https://github.com/manoloGith/craft-android craft-android
```

En el `Cargo.toml` raíz:

```toml
[workspace]
exclude = ["upstream", "craft-android"]

[patch.crates-io]
# … los [patch.crates-io] de upstream, copiados (Cargo no los hereda) …
winit = { path = "craft-android/winit" }
```

Si la app (o craft-libs, que usan las versiones nuevas de las apps de storytold) usa `rfd` o
`arboard` fuera de su crate de interfaz, añade también los parches de `vendor/` (ver
`vendor/README.md`) e instala los backends con `rfd::set_backend` y `arboard::set_backend`; los
shims de `crates/` sirven solo para las apps que usan esas crates en un único sitio.

La rev de egui/winit de upstream debe ser la de craft-android (egui `6d518fc`, winit `a517b38`).
Si upstream la mueve, actualiza craft-android primero (los parches de `winit/PATCHES.md`).

## 2. Crate de la app

```toml
[lib]
crate-type = ["cdylib", "lib"]

[dependencies]
craft-android = { path = "../../craft-android/crates/craft-android" }

[target.'cfg(target_os = "android")'.dependencies]
eframe = { version = "0.37", default-features = false, features = ["android-game-activity"] }
# Si la interfaz usa rfd/arboard: los shims, con el nombre de la crate real
rfd = { package = "rfd-android-shim", path = "../../craft-android/crates/rfd-android-shim" }
arboard = { package = "arboard-android-shim", path = "../../craft-android/crates/arboard-android-shim" }
```

La crate de interfaz de upstream también debe depender de los shims en todos los objetivos (Cargo
no admite otra fuente por objetivo para el mismo nombre): es el único cambio del fork.

### `android_main`

```rust
use craft_android::android::{self as platform, AndroidApp};

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let config = platform::Config { log_tag: "miapp", asset_dirs: vec![("models", "MIAPP_MODELS")] };
    // None: segunda llamada en el mismo proceso; CraftActivity relanza en uno nuevo.
    let Some(started) = platform::start(&app, &config) else { return };
    rfd::set_backend(Box::new(SafPickers));        // ver DexPdfCraft: android/mod.rs
    arboard::set_backend(Box::new(SystemClipboard));
    let options = platform::native_options(&app, eframe::NativeOptions::default());
    let _ = eframe::run_native("MiApp", options, Box::new(|cc| {
        platform::events::set_context(cc.egui_ctx.clone());
        Ok(Box::new(craft_android::Shell::new(MiApp::new(cc))
            .on_focus_lost(|a| a.autosave_now())
            .title(|a| a.window_title.clone())))
    }));
    platform::finish();
}
```

- **`Shell`** debe envolver a la app siempre (también en escritorio, donde no hace nada): sin él no
  llegan ratón, teclado, teclado en pantalla ni insets.
- **Copiar, cortar y pegar:** `Shell` convierte Ctrl+C, X y V de la actividad en `Event::Copy`,
  `Cut` y `Paste` con el texto del portapapeles del sistema, y lleva a ese portapapeles el texto que
  copia egui (`OutputCommand::CopyText`), como hace egui-winit en escritorio. La app no tiene que
  hacer nada; si su interfaz copia HTML o imágenes, que lo haga con `android::clipboard`.
- **Back** se convierte en la petición de cierre de egui: si la app la cancela para preguntar por
  cambios sin guardar, el diálogo aparece como en el escritorio.
- **Papel oscuro en el tema oscuro**: `.on_theme_change(|app, oscuro| …)` avisa cuando la
  interfaz pasa a oscuro o claro (al arrancar y al cambiar, también siguiendo al sistema). Todas
  las apps usan la misma paleta (`paper::DARK_PAPER` `#1E1E1E`, `paper::LIGHT_INK` `#D6D6D6`) y la
  misma regla (`paper::on_theme_change`): se pone con el tema oscuro si la página está en sus
  colores originales, se quita con el claro si sigue puesto, y nunca pisa colores elegidos por el
  usuario. Cada app lo aplica a su página, en su fork si hace falta, y solo al dibujar: el
  documento, las exportaciones y la impresión no cambian. Ejemplos:
  - DexPdfCraft: los colores de lectura de PdfCraft (`apps/dexpdfcraft/src/dark_paper.rs`).
  - DexGridCraft: `theme::dark_paper` del fork, al pintar las celdas.
  - DexDeckCraft: `RenderOpts::dark_paper` del fork, donde el renderizador crea los colores,
    solo en diapositivas de fondo blanco y nunca dentro de formas o celdas de color.
  - Las imágenes conservan sus colores en todas.
  - Si el lienzo oscuro de la app es del mismo gris que el papel (`#1E1E1E`), la página necesita
    un borde para no fundirse con él (DeckCraft).
- **«Abrir con»**: `platform::events::opened()` devuelve las rutas locales nuevas; conviértelas en
  el evento de apertura de la app en cada frame. Si la app recibe los archivos por un canal (el
  `FileIntake` de craft-libs), `platform::events::on_open(|rutas| …)` se los entrega al llegar.
- **Selectores de archivos**: un selector es otra actividad, y la pausa de la actividad espera
  al hilo de la interfaz. Si la interfaz espera la ruta en ese hilo (un `pick_open` que devuelve
  la ruta, un `rfd::FileDialog::pick_file` sin shim), **la app se cuelga**. Hay que lanzar el
  selector y recibir la respuesta más tarde: `platform::pickers::pick_then(tipo, título, filtros,
  nombre, |rutas| …)` lo abre y llama al cierre en un hilo aparte (vacío: cancelado) y despierta a
  la interfaz; el cierre suele mandar la ruta por un canal que la app lee en el siguiente frame.
  Si la interfaz no tiene un camino así, se añade al fork un enganche genérico, apagado por
  defecto:
  - WordCraft ya lo tiene (`Services::file_dialog` responde por un canal).
  - GridCraft: `Services::open_async` (de la versión web) y `Services::pick_save_async` (fork).
  - DeckCraft: `Services::picked_later` (fork): `pick_open`/`pick_save` abren el selector y
    devuelven `None`, y cuando llega la ruta DeckCraft vuelve a ejecutar lo que lo pidió.
  - PdfCraft usa `rfd` de forma asíncrona (craft-libs' `FileService` y `AsyncFileDialog`), con
    el `rfd` parcheado de `vendor/`.
- **Imprimir**: `platform::print::print_pdf(bytes, título, carpeta)` abre el diálogo del sistema.
  Si la app imprime abriendo un PDF en el visor del sistema (`file://…pdf`, como DeckCraft),
  quita ese `OutputCommand::OpenUrl` de la salida de egui tras `app.ui()` y manda el PDF a
  `print_pdf` (DexDeckCraft, `DeckApp::ui`).
- **Diagnóstico** (Ctrl+Mayús+D, «Diagnostics» en el menú del icono, informe al arrancar tras un
  fallo): solo en compilaciones depurables (APK de debug). Un release no muestra nada de eso, aunque
  sigue guardando el registro. Para cambiarlo, sobrescribe `diagnosticsEnabled()` en tu `MainActivity`.
- **Pestañas de documentos** (`craft_android::tabs`): para apps que en Android enseñan varios
  documentos en una sola ventana. `TabStrip::new(&tabs).show_panel(ui)` dibuja una tira de
  pestañas con el nombre, un punto si hay cambios sin guardar, una × y un botón +. Solo informa
  de lo pulsado (`TabAction::Activate`, `Close`, `New`), y la app lo hace con sus propios comandos:
  `Close` debe pasar por el Cerrar de la app, que pregunta si guardar. Se llama justo después de
  la cinta o la barra de herramientas, así que el fork de la app necesita un enganche ahí. Ejemplo:
  DexWordCraft (`Services::below_ribbon` en su fork).

## 3. Gradle

`settings.gradle.kts`:

```kotlin
include(":craft-activity")
project(":craft-activity").projectDir = file("<ruta>/craft-android/android/craft-activity")
```

`build.gradle.kts` raíz: `id("com.android.library") version "9.2.1" apply false`.
App: `implementation(project(":craft-activity"))` y `packaging { jniLibs { useLegacyPackaging = true } }`
si la app ejecuta programas nativos.

```kotlin
class MainActivity : CraftActivity() {
    override fun nativePrograms() = mapOf("MIAPP_TOOL" to "libtool.so")   // opcional
    override fun droppableMimeTypes() = listOf("image/png", "image/jpeg")
}
```

## 4. Manifiesto de la app

La biblioteca ya declara `RestartActivity` (proceso `:restart`) y el `FileProvider`
(`${applicationId}.files`). La app declara su actividad:

- `android:configChanges` con todos los cambios (`orientation|screenSize|screenLayout|smallestScreenSize|density|keyboard|keyboardHidden|navigation|uiMode|fontScale|locale|layoutDirection|colorMode|touchscreen|mcc|mnc|fontWeightAdjustment`): ninguno puede recrear la actividad.
- `launchMode="singleTask"`, `windowSoftInputMode="adjustResize"`, `resizeableActivity="true"`.
- `<meta-data android:name="android.app.lib_name" android:value="<lib>" />`.
- `<layout android:defaultWidth="1280dp" android:defaultHeight="800dp" …/>` para DeX.
- Meta-data de Samsung: `com.samsung.android.keepalive.density` y
  `com.samsung.android.multidisplay.keep_process_alive` = `true`.
- Intent filters `VIEW`/`EDIT`/`SEND`/`SEND_MULTIPLE` con los tipos MIME de la app.
- Acciones propias de otras apps (por ejemplo el «Abrir» de un gestor de archivos,
  `io.github.dexfiles.action.OPEN`, con su `meta-data` de extensiones): `CraftActivity` abre los
  documentos de cualquier acción que no sea `MAIN`, `VIEW`, `EDIT` ni `SEND*` desde su URI de
  datos, su `ClipData` o su `EXTRA_STREAM`; basta con declarar el `intent-filter`.
- Opcional (debug): un `activity-alias` cuyo nombre acabe en `.Diagnostics` abre el informe.

## 5. Por qué cada pieza

El porqué de cada decisión (síntoma → causa → arreglo) está en el
[PORTING-PROMPT de DexPdfCraft](https://github.com/manoloGith/DexPdfCraft/blob/main/docs/PORTING-PROMPT.md).

## 6. Marcas y comunidad de la app original

Una app portada lleva su propio nombre, así que no manda a la gente a la comunidad de la app
original desde su interfaz principal. En todas las apps Dex:

- **Sin botón de Discord en la barra de título.** Cada app de storytold dibuja su propia barra de
  título, así que se quita en su fork, con una opción que por defecto deja la app como en upstream
  (para que el commit se pueda rebasar y, si acaso, proponer). DexPdfCraft lo hace con
  `Product.discord_button = false` (fork `manoloGith/pdfcraft`, rama `dexpdfcraft/android`:
  `crates/ui-egui/src/product.rs` y `chrome.rs`). Los enlaces de Ayuda y de «Acerca de» se
  quedan: dicen sobre qué está hecha la app.
- **Sin logotipos de ArtCraft** (`docs/brand/` de cada upstream): son marcas que una versión
  modificada debe quitar.
- **«Acerca de»** presenta la app con su nombre y agradece a la app original.

Busca en cada upstream `Discord` (y `discord.gg`) en la crate de interfaz antes de empezar: algunas
lo tienen en la barra de título (PdfCraft) y otras solo en «Acerca de» (GridCraft).

## 7. Diálogo de abrir y guardar

En Android 11 y posteriores, `pickers::pick` (y con él el `rfd` parcheado y `pick_then`) abre el
diálogo de craft-android (`crates/craft-files`) en lugar del selector de Android: barra lateral
(favoritos, carpetas recientes, almacenamiento interno y tarjetas con su espacio), ruta en migas
de pan con atrás, adelante y subir, lista o cuadrícula con columnas, vista previa, nombre, filtro
de tipos y teclado de escritorio. Lo dibuja el `Shell` sobre la app; las rutas que devuelve son
reales y la app las lee y escribe directamente.

- Necesita **acceso a todos los archivos**: el permiso `MANAGE_EXTERNAL_STORAGE` va en el
  manifiesto de `craft-activity`, y la primera vez el diálogo ofrece abrir la página de Android
  que lo concede. Sin él, o en «Otra ubicación…» (Drive, documentos de otras apps), se usa el
  selector de Android como antes.
- Android 10 no tiene ese acceso: allí se usa siempre el selector de Android.
- Una app que prefiera el selector de Android llama a `android::file_dialog::set_enabled(false)`.
- Para verlo sin dispositivo: `cargo run -p craft-files --example dialog_demo -- open|save`.
- El aspecto (iconos, paleta, tipos de archivo) es el de DexFiles, que usa la misma crate.

