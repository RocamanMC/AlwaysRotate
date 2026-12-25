<div align="center">

  <img src="./app_icon.png" width="120" height="120" alt="AlwaysRotate Icon" />

  # 🔄 AlwaysRotate

  ### *Visor y rotador interactivo de ventanas en tiempo real para Windows, escrito en Rust*

  [![Release](https://img.shields.io/github/v/release/RocamanMC/AlwaysRotate?style=for-the-badge&logo=github&color=6366f1)](https://github.com/RocamanMC/AlwaysRotate/releases/latest)
  [![Language](https://img.shields.io/badge/Escrito%20en-Rust-dea584.svg?style=for-the-badge&logo=rust)](https://www.rust-lang.org/)
  [![Platform](https://img.shields.io/badge/Plataforma-Windows%2010%20%7C%2011-0078d4.svg?style=for-the-badge&logo=windows)](https://microsoft.com)
  [![Portable](https://img.shields.io/badge/Portable-~5%20MB%20(Sin%20Instalador)-10b981.svg?style=for-the-badge)](https://github.com/RocamanMC/AlwaysRotate/releases/latest)
  [![License](https://img.shields.io/badge/Licencia-MIT-f59e0b.svg?style=for-the-badge)](LICENSE)
  [![Author](https://img.shields.io/badge/Creador-Rocaman-ec4899.svg?style=for-the-badge&logo=vercel)](https://rocaman.vercel.app/)

  <br/>

  ### 📥 Descarga Directa (1 clic · Portable)

  [![Descargar AlwaysRotate.exe](https://img.shields.io/badge/Descargar%20AlwaysRotate.exe-(~5%20MB%20%C2%B7%20Windows)-10b981?style=for-the-badge&logo=windows)](https://github.com/RocamanMC/AlwaysRotate/releases/latest/download/AlwaysRotate.exe)
  &nbsp;
  [![Ver Releases](https://img.shields.io/badge/Todas%20las%20Releases-GitHub-181717?style=for-the-badge&logo=github)](https://github.com/RocamanMC/AlwaysRotate/releases)

  *Descarga `AlwaysRotate.exe`, haz doble clic y úsalo al instante. Sin instalador, sin .NET y sin dependencias.*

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
