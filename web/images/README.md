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

## Cockpit Suite, 11 de diciembre de 2026

Las galerías usan capturas de la interfaz nativa con datos de demostración.
La galería compara seis temas en escritorio y móvil. El reproductor usa Graphite como imagen de reserva. La captura histórica de Windows se conserva solo como referencia. Los archivos
`cockpit-chat.png` y `cockpit-assistants.png` muestran el chat y el editor
de perfiles de Cockpit 0.2.87. Las cuatro capturas `cluster-*.png` muestran
el tablero, el cronograma, el portafolio y la vista compacta de Cluster 0.2.34.
Se tomaron con perfiles de prueba aislados y el renderizador de GPUI.
Los nombres, encargos y equipos de las capturas son ficticios.

`app-icons.svg` conserva la geometría de los dos símbolos oficiales. Las vistas
`#cockpit` y `#cluster` comparten el acabado del icono. La nebulosa, las estrellas, las órbitas,
los planetas, el amanecer y los asteroides son capas SVG independientes. La portada
las distribuye según el ancho de pantalla. Los enlaces de Cockpit y Cluster se
mantienen fuera de las capas decorativas para poder usarlos con teclado o pantalla táctil.

El control de pausa guarda la preferencia en el navegador. La opción de reducir
movimiento del sistema tiene prioridad. La portada también suspende las animaciones
cuando sale de la pantalla o se oculta la pestaña.
