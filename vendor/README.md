# Crates vendorizados con parches para Android

Upstream (craft-libs) usa ya `rfd` y `arboard` directamente para los diálogos y el portapapeles,
así que un shim dentro de la crate de interfaz de cada app ya no cubre Android. Aquí están esas
crates tal como se publicaron, con un backend Android que la app instala, y la única crate de
craft-libs que no compila en Android. Las apps las aplican con `[patch]` (ver
`docs/integrate.md`); en los demás sistemas se comportan como las originales.

| Crate | Versión base | Parche |
|---|---|---|
| `rfd` | 0.17.2 (crates.io) | `src/backend/android.rs`: selectores y mensajes por un `Backend` que la app instala con `rfd::set_backend` (misma forma que `rfd-android-shim`). Los diálogos síncronos bloquean su hilo hasta la respuesta: no llamarlos desde el hilo de la interfaz. |
| `arboard` | 3.7.0 (crates.io) | `src/platform/android.rs`: portapapeles por un `Backend` que la app instala con `arboard::set_backend` (misma forma que `arboard-android-shim`). |
| `craft-platform-<rev>` | craft-libs en la revisión que fije cada upstream (`0a6e42b` PdfCraft, `0b8bbaf` WordCraft…) | `src/clipboard/offer/android.rs` (de `craft-platform-android-offer.rs`): en Android la escritura va solo por arboard; antes compilaba el código de Wayland/X11 (su `cfg(unix)` incluye Android, sus dependencias no). Lo genera `scripts/vendor-craft-platform.py <rev>`. |

Las líneas tocadas llevan un comentario `craft-android`. Al subir upstream la versión de `rfd` o
`arboard`, vuelve a copiar la nueva desde el registro y aplica de nuevo los parches. Para una
revisión de craft-libs nueva, ejecuta `cargo fetch` en la app y luego
`scripts/vendor-craft-platform.py <revisión completa>`.

```toml
[patch.crates-io]
rfd = { path = "craft-android/vendor/rfd" }
arboard = { path = "craft-android/vendor/arboard" }

[patch."https://github.com/storytold/craft-libs"]
craft-platform = { path = "craft-android/vendor/craft-platform-<rev>" }
```
