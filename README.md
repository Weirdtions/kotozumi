<p align="center">
  <img src="assets/icon.svg" width="76" height="76" alt="Kotozumi icon">
</p>

<h1 align="center">Kotozumi — 言積み</h1>

<p align="center">
  Aplicación de escritorio multiplataforma (Linux / Wayland-Hyprland y Windows) para organizar, lanzar, leer y minar Visual Novels en japonés con integración nativa a <strong>Jiten</strong>, <strong>texthookers WebSocket</strong> y <strong>AnkiConnect</strong>.
</p>

---

## Capacidades principales

| Módulo | Descripción |
|---|---|
| **Biblioteca & Jiten** | Cuadrícula de carátulas cacheadas localmente, búsqueda por título o VNDB ID, badge de dificultad, cobertura de vocabulario y almacenamiento seguro de `X-Api-Key` en el llavero del SO. |
| **Lanzador multiplataforma** | Ejecución directa en Windows y soporte en Linux para `wine`, `umu-run` y Proton (autodetectado) con `WINEPREFIX`, `LANG=ja_JP.UTF-8` y `LC_ALL=ja_JP.UTF-8`. |
| **Reader & Telemetría AFK** | Ventana secundaria `Kotozumi Reader` conectada por WebSocket a LunaTranslator/Textractor, deduplicación, conteo de caracteres japoneses, pausa automática por AFK, CPM/CPH en vivo, heatmap de 365 días y rachas. |
| **Diccionario offline (< 5 ms)** | Importación de diccionarios Yomitan ZIP (Jitendex/JMdict), descarga en 1 clic de frecuencias Jiten (Global + VN), deinflector japonés en Rust y popup interactivo con `Shift + Hover`. |
| **Vocabulario conocido** | Sincronización de `known_words` desde AnkiConnect y Jiten, más marcado manual desde el popup del lector. |
| **Minado en 1 clic a Anki** | Creación de tarjetas con `M` o 1 clic, mapeo de 7 campos, captura de ventana de la VN (Hyprland `hyprctl` + `grim` / Win32 `PrintWindow`) y recorte de audio desde ring buffer en RAM (PipeWire / WASAPI → Opus con fallback a WAV). |

---

## Instalación

### Arch Linux / CachyOS

**Opción rápida (binario oficial desde AUR):**

```bash
paru -S kotozumi-bin
```

*(También compatible con `yay -S kotozumi-bin`.)*

**Compilación local desde fuente:**

```bash
git clone https://github.com/Weirdtions/kotozumi.git
cd kotozumi/packaging/arch
makepkg -si
```

---

### Ubuntu / Debian (repositorio APT en GitHub Pages)

Añade la clave GPG firmada y la fuente APT oficial:

```bash
curl -fsSL https://weirdtions.github.io/kotozumi/kotozumi.gpg | sudo tee /usr/share/keyrings/kotozumi.gpg >/dev/null
echo 'deb [arch=amd64 signed-by=/usr/share/keyrings/kotozumi.gpg] https://weirdtions.github.io/kotozumi stable main' | sudo tee /etc/apt/sources.list.d/kotozumi.list >/dev/null
sudo apt update && sudo apt install kotozumi
```

---

### Windows 10 / 11

**Vía Winget:**

```powershell
winget install Weirdtions.Kotozumi
```

**Instaladores directos:** descarga `Kotozumi_1.0.0_x64-setup.exe` (NSIS, instalación por usuario) o `Kotozumi_1.0.0_x64_en-US.msi` desde [GitHub Releases](https://github.com/Weirdtions/kotozumi/releases).

---

### Linux portable (AppImage)

Descarga `Kotozumi_1.0.0_amd64.AppImage` desde [GitHub Releases](https://github.com/Weirdtions/kotozumi/releases) y ejecútalo directamente:

```bash
chmod +x Kotozumi_1.0.0_amd64.AppImage
./Kotozumi_1.0.0_amd64.AppImage
```

> **Nota para compilación local de AppImage en Arch / CachyOS:** las herramientas de `linuxdeploy` pueden fallar al ejecutar `strip` sobre binarios recientes de Arch. Si generas un AppImage localmente en Arch, compila con:
> ```bash
> NO_STRIP=true pnpm tauri build --bundles appimage
> ```

---

## Guía rápida de puesta en marcha

1. **Conecta tu cuenta de Jiten (opcional, recomendado):**
   Abre **Ajustes → Integración con Jiten**, pega tu `X-Api-Key` (`ak_...`) y pulsa **Guardar y verificar**. La clave se almacena únicamente en el llavero nativo del sistema operativo.
2. **Agrega tu primera Visual Novel:**
   En **Biblioteca**, pulsa **Agregar VN**, elige el ejecutable (`.exe`), busca el título o VNDB ID (ej. `v2002`) para descargar carátula, dificultad y cobertura, y ajusta `WINEPREFIX`/runner si usas Linux.
3. **Instala el diccionario offline y las frecuencias:**
   - Descarga [Jitendex en formato Yomitan (.zip)](https://jitendex.org/pages/downloads.html).
   - Ve a **Ajustes → Diccionario offline**, importa el `.zip` y pulsa **Descargar / actualizar Global + VN** para cargar las listas de frecuencia de Jiten.
4. **Conecta tu texthooker (LunaTranslator o Textractor):**
   Activa la salida WebSocket en `ws://127.0.0.1:2333` (configurable en **Ajustes → Texthooker y Lectura**) y abre **Kotozumi Reader** desde la barra lateral o automáticamente al lanzar un juego.
5. **Configura AnkiConnect y mina en 1 clic:**
   - Con Anki abierto y el complemento [AnkiConnect](https://ankiweb.net/shared/info/2055492159) escuchando en `http://127.0.0.1:8765`, entra en **Ajustes → Minado a Anki**.
   - Selecciona tu mazo destino, tipo de nota, mapeo de campos y activa captura de ventana y/o audio. Usa **Probar captura y audio** para validar sin crear tarjetas.
   - Durante la lectura, mantén **`Shift + Hover`** sobre cualquier palabra para abrir el diccionario y pulsa **`M`** (o el botón **Minar a Anki**) para crear la tarjeta.

---

## Integración con Hyprland

Kotozumi incluye reglas listas para posicionar `Kotozumi Reader` como panel lateral flotante sin robar foco a la Visual Novel:

- **Hyprland v0.53+ (`hyprlang`, sintaxis `windowrule { ... }`):** añade a tu `~/.config/hypr/hyprland.conf`:
  ```conf
  source = /ruta/a/kotozumi/packaging/hyprland/kotozumi.conf
  ```
- **Hyprland con configuración Lua (v0.57+):** consulta la variante equivalente en [packaging/hyprland/kotozumi.lua](packaging/hyprland/kotozumi.lua).

Ambos archivos incluyen variantes comentadas para modo mosaico dedicado (`workspace 8 silent`) y *special workspace* (`SUPER + R`), así como indicaciones para ajustar `size` y `move` si utilizas Waybar o Quickshell.

---

## Desarrollo y pruebas

### Requisitos
- Rust `>= 1.82` (toolchain estable con `clippy`)
- Node.js `>= 22` y `pnpm`
- Dependencias nativas de Tauri v2 en Linux (`webkit2gtk-4.1`, `gtk3`, `libsecret`, `libsoup3`, `librsvg`, `openssl`, `pkgconf`)

### Comandos principales

```bash
# Instalar dependencias frontend
pnpm install

# Ejecutar en modo desarrollo (hot reload + ventana nativa Tauri)
pnpm tauri dev

# Verificación de tipos y build de frontend
pnpm tsc --noEmit && pnpm build

# Comprobación, lint estricto y tests del backend Rust
(cd src-tauri && cargo check --all-targets && cargo clippy --all-targets -- -D warnings && cargo test)

# Benchmark de importación y latencia del diccionario offline
(cd src-tauri && cargo run --release --example dictionary_bench -- /ruta/a/jitendex.zip)
```

Para publicar nuevas versiones y administrar los canales de distribución (GitHub Releases, APT, AUR y Winget), consulta la guía de mantenedor en [docs/RELEASING.md](docs/RELEASING.md).

---

## Licencia

Distribuido bajo licencia [MIT](LICENSE).
