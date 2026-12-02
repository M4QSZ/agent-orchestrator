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
