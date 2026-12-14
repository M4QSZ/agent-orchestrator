# Google Colab en Cockpit

En el chat, escribe `/colab status` para consultar el saldo y las sesiones. Los trabajos se ejecutan en Google y pueden consumir unidades de cómputo. La disponibilidad de cada GPU cambia. La [CLI de Colab](https://github.com/googlecolab/google-colab-cli) debe tener una cuenta conectada.

## Trabajar con archivos

Usa una ruta del proyecto o una ruta absoluta. Pon comillas alrededor de las rutas con espacios. Cada comando envía el archivo seleccionado a una sesión temporal. Cockpit guarda el resultado en el Mac y cierra esa sesión. Si el destino ya existe, elige otro nombre.

| En el chat | Resultado |
| --- | --- |
| `/colab run media upscale "foto local.jpg" grande.png` | PNG proporcional con 3840 píxeles en el lado largo. Respeta imágenes mayores. |
| `/colab run media cutout producto.png recorte.png` | PNG con transparencia. |
| `/colab run media transcribe entrevista.mp4 voz.srt` | Subtítulos con marcas de tiempo. |
| `/colab run media video toma.mov limpio.mp4` | MP4 H.264 con reducción ligera de ruido y audio AAC, si la toma tiene audio. |
| `/colab run audio stems mezcla.wav pistas.tar.gz` | Pistas de voz, bajo, batería y otros sonidos. |
| `/colab run 3d objeto.png objeto.glb` | Malla GLB. Conviene usar una imagen del objeto aislado sobre transparencia. |

Las tareas de imagen usan CPU por defecto. Los subtítulos, el video, la separación de audio y la generación 3D solicitan una GPU. La primera ejecución puede tardar mientras se descargan los modelos en la sesión temporal. Algunos modelos opcionales requieren acceso adicional o tienen restricciones de licencia.

## Modelo de código

1. Escribe `/colab start small` para solicitar una T4. Entra en el selector de modelos y elige el modelo de Colab cuando aparezca. Para solicitar una L4 usa `/colab start medium --gpu l4`.
2. Trabaja con el modelo mientras la sesión esté activa. El túnel escucha en `127.0.0.1`. El procesamiento se realiza en Colab.
3. Al terminar, escribe `/colab stop` y comprueba el consumo con `/colab status`. Si tienes otros notebooks en ejecución, seguirán consumiendo recursos. `/colab idle 15` configura el cierre tras 15 minutos de inactividad mientras Cockpit está abierto.

Para el modelo de código, la CLI y OpenSSH deben usar la misma identidad. Cockpit reconoce una clave dedicada en `~/.ssh/id_ed25519_colab`. El resto de trabajos puede ejecutarse sin esa clave.

## Automatización

La herramienta `cockpit_colab` acepta `run_media`, `run_audio`, `run_3d` y `start_llm`. Para procesar una carpeta desde un agente, indica la ruta, el tipo de tarea y el destino. Ejecuta los archivos de uno en uno y comprueba cada resultado. Nunca incluyas claves ni credenciales en las solicitudes.
