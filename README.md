<div align="center">

  <img src="./app_icon.png" width="110" height="110" alt="AlwaysRotate" />

  <h1>AlwaysRotate</h1>

  <p><strong>Visor y rotador interactivo de ventanas en tiempo real para Windows, escrito en Rust.</strong></p>

  <p>
    <a href="https://github.com/RocamanMC/AlwaysRotate/releases/latest"><img src="https://img.shields.io/github/v/release/RocamanMC/AlwaysRotate?style=flat-square&color=7c3aed&label=Release" alt="Release" /></a>
    <img src="https://img.shields.io/badge/Rust-2021-f97316?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0ea5e9?style=flat-square&logo=windows&logoColor=white" alt="Windows" />
    <img src="https://img.shields.io/badge/Portable-5%20MB-10b981?style=flat-square" alt="Portable" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/Licencia-MIT-64748b?style=flat-square" alt="MIT" /></a>
    <a href="https://rocaman.vercel.app/"><img src="https://img.shields.io/badge/By-Rocaman-ec4899?style=flat-square" alt="Rocaman" /></a>
  </p>

  <br/>

  <a href="https://github.com/RocamanMC/AlwaysRotate/releases/latest/download/AlwaysRotate.exe">
    <img src="https://img.shields.io/badge/Descargar%20AlwaysRotate.exe-5%20MB%20Portable-10b981?style=for-the-badge&logo=windows&logoColor=white" alt="Descargar AlwaysRotate.exe" />
  </a>

  <p><sub>Un solo ejecutable portable para Windows · Sin instalador, sin .NET y sin dependencias · <a href="https://github.com/RocamanMC/AlwaysRotate/releases">Ver todas las versiones</a></sub></p>

</div>

---

## 🎨 Dos Estilos de Interfaz: Moderno y Retro

Puedes alternar al instante entre dos estilos completos desde **Ajustes → General → Estilo de Interfaz**, además de elegir entre **7 paletas de color**:

### ✨ Estilo Moderno (Morado / Índigo con iconos de color)

| Vista Normal | Modo Ventana (Menú auto-ocultable) | Panel de Ajustes |
| :---: | :---: | :---: |
| ![Estilo Moderno - Vista Normal](./assets/preview-moderno.png) | ![Estilo Moderno - Modo Ventana](./assets/zen-moderno.png) | ![Estilo Moderno - Ajustes](./assets/ajustes-moderno.png) |

### 👾 Estilo Retro (Verde pixelado clásico con fuente Monocraft)

| Vista Normal | Modo Ventana (Menú auto-ocultable) | Panel de Ajustes |
| :---: | :---: | :---: |
| ![Estilo Retro - Vista Normal](./assets/preview-retro.png) | ![Estilo Retro - Modo Ventana](./assets/zen-retro.png) | ![Estilo Retro - Ajustes](./assets/ajustes-retro.png) |

---

## 📌 ¿Qué es AlwaysRotate?

**AlwaysRotate** captura cualquier ventana de Windows en tiempo real (ideal para videollamadas de WhatsApp, apps verticales o pantallas secundarias giradas), la rota al vuelo (**0°, 90°, 180°, 270°**) y reenvía tus **clics, dobles clics, rueda del ratón y teclado** con precisión matemática directamente a la ventana original.

```mermaid
flowchart LR
    A["🪟 Ventana Objetivo<br/>(WhatsApp, Explorador, App...)"] -->|Captura nativa 60/120 FPS| B["⚡ Motor Rust<br/>(Rotación 0° / 90° / 180° / 270°)"]
    B -->|Renderizado egui / OpenGL| C["🖥️ Visor Interactivo<br/>(Normal, Ventana o Pantalla Completa)"]
    C -->|Mapeo inverso de coordenadas| D["🖱️ Clics, Doble Clic, Rueda y Teclas<br/>(Reenvío exacto a la ventana real)"]
```

---

## ✨ Características Principales

| Función | Descripción |
| :--- | :--- |
| 🦀 **Nativo en Rust (~5 MB)** | Binario único ultrarrápido sin dependencias externas ni consumo innecesario de RAM. |
| 🎨 **2 Estilos + 7 Paletas** | Alterna entre **Moderno** (redondeado con iconos de colores) y **Retro** (pixelado verde) + paletas Índigo, Retro, Esmeralda, Amatista, Carmesí, Ámbar y Glaciar. |
| 🖱️ **Interacción Real + Doble Clic** | Haz clic, **doble clic** (abrir carpetas, etc.), scroll y escribe directamente sobre la imagen rotada. |
| 🪟 **Modo Ventana (`F10`) y Completa (`F11`)** | Redimensionado sincronizado con la ventana original y barra flotante oculta que aparece al acercar el ratón arriba a la derecha. |
| 👻 **Modo Fantasma** | Oculta la ventana original para no tener duplicados en pantalla mientras sigues controlándola desde AlwaysRotate. |
| 📞 **Reacción al Colgar Llamada** | Configura qué hacer automáticamente si termina la llamada o se cierra la ventana (limpiar, volver a WhatsApp o cerrar app). |
| ⌨️ **Atajos Globales Reconfigurables** | Personaliza todos los atajos desde **Ajustes → Atajos** y activa el arranque con Windows si lo deseas. |

---

## ⌨️ Atajos de Teclado por Defecto

| Atajo | Acción |
| :---: | :--- |
| <kbd>Esc</kbd> | Salir de Pantalla Completa / Modo Ventana o cerrar Ajustes |
| <kbd>F10</kbd> | Alternar **Modo Ventana** (con menú auto-ocultable) |
| <kbd>F11</kbd> | Alternar **Pantalla Completa** |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>R</kbd> | Rotar automáticamente la ventana activa actual |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>G</kbd> | Alternar **Modo Fantasma** (ocultar/mostrar ventana original) |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>→</kbd> / <kbd>Espacio</kbd> | Girar **+90°** |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>P</kbd> | Alternar **Fijo** (siempre encima) |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>I</kbd> | Activar / desactivar reenvío de clics |

---

## 🛠️ Compilar desde el código fuente (Rust)

Si prefieres compilarlo tú mismo en Windows:

```powershell
git clone https://github.com/RocamanMC/AlwaysRotate.git
cd AlwaysRotate
cargo build --release
```

El ejecutable generado estará en `target\release\always_rotate.exe`.

> [!NOTE]
> La versión anterior escrita en C# / WPF se conserva en la rama [`legacy`](https://github.com/RocamanMC/AlwaysRotate/tree/legacy).

---

<div align="center">
  Hecho por <a href="https://rocaman.vercel.app/">Rocaman</a> · Licencia <a href="LICENSE">MIT</a>
</div>
