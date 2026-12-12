# Capturas de Cockpit

`cockpit-windows-demo.jpg` es una captura de la aplicación nativa Rust/GPUI para Windows.
No es una reconstrucción HTML ni una imagen generada.

El perfil se prepara con `node scripts/start-showcase-demo.mjs`. Sus tres proyectos y
conversaciones son ficticios. El proceso tiene directorios de usuario, configuración,
estado y proveedores aislados bajo `target/showcase/profile-capture/`; no se copian historiales
ni credenciales. Los motores CLI quedan fuera del PATH de ese proceso y no se envían prompts.

Preparación de la copia para capturas (sin reemplazar el ejecutable principal):

```powershell
cargo rustc --release -p orchestrator-ui --bin orchestrator-ui -- -C opt-level=1 -C codegen-units=16 -o target/showcase/CockpitShowcase.exe
node scripts/start-showcase-demo.mjs
```

El modo `COCKPIT_SHOWCASE=1` omite el descubrimiento y refresco de cuentas al iniciar,
y llama a la ventana `Cockpit Demo` para distinguirla de la sesión habitual.

La captura se toma solamente de la ventana demo. El sitio sirve recursos de `web/`;
`/observatory` utiliza `web/observatory.html`, con datos de ejemplo. No se publica
el Observatorio local generado en `docs/`.

Para ver la web: `npm start`, después abrir `http://localhost:3000/#vista-real`.

## Cockpit Suite, 12 de diciembre de 2026

Las galerías usan capturas de la interfaz nativa con datos de demostración.
La galería compara seis temas en escritorio y móvil. Si un video falla, el reproductor muestra la portada de la suite, el escritorio Graphite o el tablero de Cluster, según el video seleccionado. La captura histórica de Windows se conserva solo como referencia. Los archivos
`cockpit-chat.png` y `cockpit-assistants.png` muestran el chat y el editor
de perfiles de Cockpit 0.2.90. Las cuatro capturas de Cluster 0.2.37 muestran
el tablero, el cronograma, el portafolio y la vista compacta.
Las vistas previas en WebP de 1360 px de ancho proceden de las capturas de escritorio.
Al abrir la galería se carga el original. Si falta una vista previa, la galería usa la captura completa.
Se tomaron con perfiles de prueba aislados y el renderizador de GPUI.
Los nombres, encargos y equipos de las capturas son ficticios.

Los archivos `LogoCockpit.svg` y `LogoCluster.svg` son los originales completos.
La órbita decorativa no cambia el área de cada enlace. Las capturas de demostración
usan el nombre Pit en ambas apps sin modificar perfiles personales.
La portada admite `?sky=orbit`, `?sky=aurora`, `?sky=eclipse` y `?sky=atlas`.
Cada elección manual se guarda en el navegador. El puntero conecta estrellas
en la vista de constelaciones. La pausa y el movimiento reducido se aplican a todas las capas.

## Entrega de la web bilingüe

Las versiones de las capturas históricas indicadas arriba describen el material de origen.
Las novedades del 12 de diciembre de 2026 proceden de la entrada v0.2.92 de
`CHANGELOG.md` de Cockpit y de la entrada v0.2.39 de `RELEASE_NOTES` de Cluster
en `src/updater.rs`.

El idioma predeterminado es inglés. La selección manual se guarda en el navegador.
Los enlaces admiten `?lang=es` o `?lang=en` antes del fragmento, por ejemplo
`/?lang=es#demo-cluster`. Los tres destinos son `#demo-suite`, `#demo-cockpit`
y `#demo-cluster`. El acceso corto `#demo` abre el tráiler de la suite.

Al abrir el reproductor, Auto usa la versión vertical en pantallas de hasta
680 px en orientación vertical. Los botones 16:9 y 9:16 permiten elegir otro formato.
Usa Tab para recorrer los controles, las flechas izquierda y derecha, Inicio o Fin
para cambiar la selección en cada grupo y Esc para cerrar el diálogo.
El idioma y el formato conservan el tiempo de reproducción. Cambiar de demo inicia
el nuevo video desde el principio.

### Imágenes por idioma

Se conservan los originales de ES en `/images/` y `/previews/`. Para EN se necesita
una versión en inglés de cada una de las siguientes imágenes. Los logotipos,
los fondos SVG y las mascotas se comparten. Las tres hojas de 480 × 480 px proceden
de `crates/ui/assets/pets`. El selector utiliza la primera fila de cada una.

```text
/images/en/cluster-board.png
/images/en/cluster-mobile.png
/images/en/cluster-portfolio.png
/images/en/cluster-timeline.png
/images/en/cockpit-assistants.png
/images/en/cockpit-chat.png
/images/en/cockpit-suite.jpg
/images/en/desktop-catppuccin-mocha.jpg
/images/en/desktop-cockpit-graphite.jpg
/images/en/desktop-everforest-dark.jpg
/images/en/desktop-paper-light.jpg
/images/en/desktop-rose-pine.jpg
/images/en/desktop-simple-mode.jpg
/images/en/desktop-tokyo-night.jpg
/images/en/mobile-catppuccin-mocha.png
/images/en/mobile-cockpit-graphite.png
/images/en/mobile-everforest-dark.png
/images/en/mobile-paper-light.png
/images/en/mobile-rose-pine.png
/images/en/mobile-tokyo-night.png
/previews/en/cluster-board.webp
/previews/en/cluster-portfolio.webp
/previews/en/cluster-timeline.webp
/previews/en/cockpit-assistants.webp
/previews/en/cockpit-chat.webp
/previews/en/desktop-cockpit-graphite.webp
```

### Videos y pósteres

Los doce MP4 y los seis JPG se entregan por separado. La página no utiliza los
archivos históricos `cockpit-showcase*`.

```text
/media/cluster-en-16x9.mp4
/media/cluster-en-9x16.mp4
/media/cluster-en.jpg
/media/cluster-es-16x9.mp4
/media/cluster-es-9x16.mp4
/media/cluster-es.jpg
/media/cockpit-en-16x9.mp4
/media/cockpit-en-9x16.mp4
/media/cockpit-en.jpg
/media/cockpit-es-16x9.mp4
/media/cockpit-es-9x16.mp4
/media/cockpit-es.jpg
/media/suite-en-16x9.mp4
/media/suite-en-9x16.mp4
/media/suite-en.jpg
/media/suite-es-16x9.mp4
/media/suite-es-9x16.mp4
/media/suite-es.jpg
```

### Verificación local

En la carpeta `web`, ejecuta `node --test --test-concurrency=1` para probar las rutas,
el comportamiento simulado y los recursos ya presentes. Cuando estén todos los archivos,
`CHECK_SITE_ASSETS=1 node --test --test-concurrency=1` exige que cada uno exista y tenga contenido.
La comprobación de archivos no evalúa el idioma de las imágenes ni decodifica los videos.

En la revisión visual, comprueba los dos idiomas, la ampliación de capturas, los seis
temas y la reproducción de cada demo en ambas orientaciones. Revisa también la pausa
de animaciones, el movimiento reducido y el foco del teclado al cerrar los diálogos.
