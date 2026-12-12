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
La galería compara seis temas en escritorio y móvil. El reproductor usa Graphite como imagen de reserva. La captura histórica de Windows se conserva solo como referencia. Los archivos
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
