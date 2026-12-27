<p align="center">
  <img src="docs/portada.png" alt="OPLaser" width="100%">
</p>

<p align="center">
  <b>Diseñá, previsualizá y grabá con tu láser GRBL.</b><br>
  Gratis, en español e inglés, y en un solo archivo.
</p>

<p align="center">
  <a href="https://github.com/chichovich20/OPLaser/releases/latest/download/OPLaser.exe"><img src="https://img.shields.io/badge/Descargar_para_Windows-0891C3?style=for-the-badge" alt="Descargar para Windows"></a>
</p>

<p align="center">
  <a href="https://github.com/chichovich20/OPLaser/releases/latest"><img src="https://img.shields.io/github/v/release/chichovich20/OPLaser?label=versi%C3%B3n&color=0891C3" alt="Última versión"></a>
  <a href="https://github.com/chichovich20/OPLaser/actions/workflows/publicar.yml"><img src="https://github.com/chichovich20/OPLaser/actions/workflows/publicar.yml/badge.svg" alt="Estado de la compilación"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licencia-MIT-0891C3" alt="Licencia MIT"></a>
</p>

![Pantalla principal de OPLaser](docs/principal.png)

## Qué podés hacer

- **Diseñar:** formas, líneas y texto con las fuentes de tu PC. Unir, restar y alinear figuras.
- **Importar:** CorelDRAW (CDR), SVG, DXF e imágenes PNG, JPG, BMP y GIF.
- **Cargar diseños de la web:** los de [op-laser.com](https://op-laser.com), sin salir de la app.
- **Trabajar por capas:** cada color tiene su modo, velocidad, potencia y cantidad de pasadas.
- **Ver antes de grabar:** recorrido del láser y tiempo estimado.
- **Controlar la máquina:** marco, inicio, pausa, movimiento manual y consola GRBL.
- **Guardar tus ajustes:** biblioteca de materiales.
- **Encontrar los valores de cada material** con una grilla de prueba.
- **Recuperar el diseño** si se corta la luz o la app se cierra de golpe.
- **Usar un rotativo** para piezas cilíndricas.

| Ajustes de cada capa | Vista previa |
|:---:|:---:|
| ![Editor de capa](docs/capas.png) | ![Vista previa](docs/vista.png) |

## Instalación

1. [Descargá `OPLaser.exe`](https://github.com/chichovich20/OPLaser/releases/latest/download/OPLaser.exe). No hace falta instalar nada: se abre con doble clic.
2. Si Windows muestra **"Windows protegió su PC"**, tocá **Más información > Ejecutar de todas formas**. Aparece porque el programa todavía no tiene firma digital. En cada versión está el código SHA-256 para comprobar la descarga.
3. Enchufá el láser y encendelo. OPLaser busca el puerto y se conecta solo.
4. Si la app abre en inglés, cambiala en **Language > Español**.

**Actualizaciones:** desde la versión 1.0.3, la app avisa al abrirse si hay una nueva y se actualiza sola si aceptás.

**Requisitos:** Windows 10 u 11 de 64 bits y una grabadora con **GRBL**.

## Conexión y drivers

| Chip USB | Dónde es habitual | Driver |
|---|---|---|
| CH340 / CH341 | La mayoría de los láseres y placas CNC | [WCH](https://www.wch-ic.com/downloads/CH341SER_EXE.html) |
| CP2102 / CP2104 | Placas ESP32 con Wi-Fi | [Silicon Labs](https://www.silabs.com/developers/usb-to-uart-bridge-vcp-drivers?tab=downloads) |
| FT232 (FTDI) | Algunas placas y Arduinos originales | [FTDI](https://ftdichip.com/drivers/vcp-drivers/) |
| USB nativo | STM32, ESP32-S2/S3 | Incluido en Windows 10 y 11 |

¿No sabés cuál tenés? En la app, abrí **Ayuda > Conectar tu láser** y tocá **Revisar el chip USB de mi láser**.

Lo que define la compatibilidad es que la máquina use GRBL, no la marca ni el chip. Los equipos con un sistema propio pueden no funcionar.

## Primer grabado

1. En **Dispositivos**, cargá el ancho y el alto de tu máquina.
2. Dibujá, escribí un texto o importá un archivo.
3. Hacé doble clic en la capa y elegí **Línea** para cortar o **Relleno** para grabar. Ajustá velocidad y potencia.
4. Revisá el recorrido con **Vista previa** (`Alt + P`).
5. Tocá **Marco** para comprobar la posición sobre el material.
6. Con las gafas puestas, tocá **Iniciar**.

Empezá siempre con poca potencia y sobre un descarte: los valores cambian según la máquina y el material.

<details>
<summary><b>Atajos de teclado</b></summary>

| Atajo | Acción |
|---|---|
| `Ctrl + N` / `Ctrl + O` | Proyecto nuevo / abrir |
| `Ctrl + S` / `Ctrl + Shift + S` | Guardar / guardar como |
| `Ctrl + I` | Importar |
| `Ctrl + Z` / `Ctrl + Y` | Deshacer / rehacer |
| `Ctrl + D` | Duplicar |
| `Ctrl + G` / `Ctrl + U` | Agrupar / desagrupar |
| `Ctrl + L` / `R` / `E` / `T` | Línea / rectángulo / elipse / texto |
| `Alt + P` | Vista previa |

</details>

## Archivos de CorelDRAW

OPLaser abre archivos `.cdr` sin tener CorelDRAW instalado. Está probado con las versiones 11, X4, X5, X7, 2018 y 2021. Importa formas y curvas con sus medidas reales, y pone cada color en una capa.

- **Textos:** antes de guardar en Corel, seleccioná todo y convertilo a curvas (`Ctrl + Q`).
- **Imágenes y rellenos especiales:** no se importan. Si falta algo, la app te avisa.
- **Varias páginas:** se importa la primera que tenga dibujo.

## Seguridad

> [!WARNING]
> Un láser puede causar ceguera e incendios.
> - Usá gafas adecuadas para la longitud de onda de tu láser.
> - No dejes la máquina trabajando sola y tené un matafuegos cerca.
> - Trabajá con ventilación. **No cortes PVC ni vinilo:** liberan gases tóxicos.
> - Ante una emergencia, usá el botón de la máquina o desenchufala. No dependas del programa.

## Si algo falla

| Problema | Qué probar |
|---|---|
| No aparece ningún puerto | Cambiá el cable (algunos solo cargan) y revisá el driver |
| No conecta | Cerrá los otros programas de láser: solo uno puede usar el puerto |
| Dice "Alarma" | En la pestaña **Mover**, tocá **Desbloquear ($X)** |
| Otro error | Copiá el texto de la **Consola** y [abrí un reporte](https://github.com/chichovich20/OPLaser/issues/new/choose) |

## Compilar desde el código

Necesitás [Rust](https://rustup.rs):

```
git clone https://github.com/chichovich20/OPLaser.git
cd OPLaser
cargo build --release
```

El programa queda en `target\release\OPLaser.exe`. En Windows con el toolchain GNU podés usar `compilar.bat`, que también busca MinGW. Las pruebas se corren con `cargo test`.

## Colaborar

Los reportes y las mejoras son bienvenidos. Si probaste OPLaser con tu máquina, contá qué modelo y qué placa usa: ayuda a saber con cuáles funciona.

## Licencia

[MIT](LICENSE). El programa se entrega sin garantía.

El lector de CorelDRAW ([`src/cdr.rs`](src/cdr.rs)) usa la licencia [MPL 2.0](https://mozilla.org/MPL/2.0/), porque está basado en el trabajo del proyecto [libcdr](https://wiki.documentfoundation.org/DLP/Libraries/libcdr).
