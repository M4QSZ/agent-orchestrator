# Cockpit por pases

## 1. Ventana y paneles de Windows

El marco de Windows 11 solicita un único recorte al compositor. En Windows 10, cuando el atributo no está disponible, se recorta la ventana completa en píxeles físicos. El material se vuelve a aplicar al mostrar la ventana y después de la primera pintura. Los paneles tienen su cierre a la izquierda y una franja reservada para minimizar, maximizar y cerrar. Archivos y Roblox Studio tienen entradas independientes.

Para aceptar el cambio, probar inicio en frío, cambio de tema, ajuste del deslizador, ventana restaurada, maximizada, acoplada y a pantalla completa. Repetir a 100 %, 125 %, 150 % y 200 % de escala, con un fondo de alto contraste y al mover la ventana entre monitores. Verificar que los controles de los paneles no activan los de la ventana y que el fondo no sobresale. Comparar con Mac sin presuponer que Windows reproduce el material de Apple.

## 2. Terminal y trabajos en cola

En Terminal, seleccionar Salida o pulsar el proceso en la franja del chat. La salida de trabajos gestionados se abre junto a la terminal interactiva. Para procesos externos, se identifica el PID y se distingue la actividad del agente de la salida real. Un proceso que ya empezó sin una tubería compartida no permite recuperar de forma fiable su salida anterior.

Probar dos trabajos en distintos proyectos, cambiar la selección mientras se ejecutan, cancelar uno y verificar que la shell conserva su sesión. El siguiente paso para ampliar la cobertura es conectar stdout y stderr desde el inicio de cada ejecutor que acepte redirección y conservar la asociación entre chat, ejecución y proceso.

## 3. Recursos y fluidez

Cada chat local puede consultar `cockpit_resources`. Para compilaciones y tareas pesadas, usar `pc_run_command_queued`. La cola comprueba CPU, RAM y volumen del proyecto antes de iniciar el trabajo. Calcula el paralelismo de Cargo y CMake con la memoria disponible y los núcleos libres, respetando las opciones explícitas. Las herramientas externas que arrancan procesos por su cuenta quedan fuera de la cola.

La terminal y la vista de Chromium reciben avisos de cambios. El decodificador procesa la imagen más reciente fuera del hilo de interfaz. GPUI presenta al ritmo que admiten el sistema y la pantalla. No mantener un bucle de dibujo cuando nada cambia.

Medir CPU en reposo, pico de memoria, tiempo al primer texto y percentil 95 del tiempo entre cuadros. Comparar la misma conversación, vídeo y compilación, con el equipo conectado y en batería. Simular presión de memoria y comprobar que la cola reanuda el trabajo al recuperarse.

## 4. Navegador integrado

Mantener WebView2 en Windows, WKWebView en macOS y Chromium mediante CDP en Linux. Compartir la integración mediante el servidor MCP de Rust. En el navegador, activar IA con Control de PC habilitado. La autorización es del chat actual y se desactiva al cerrar el panel o cambiar de chat.

`cockpit_browser` lee texto y controles visibles. Admite `query`, `limit` y `since`. Repetir la misma consulta con la revisión recibida devuelve una respuesta corta si nada cambió. Para acciones complejas, mantener los puentes de automatización existentes. Usar capturas para lienzos, imágenes y revisión visual.

Comprobar los tres motores con formularios, pestañas y páginas largas. Comparar el consumo de tokens de una lectura completa, una consulta filtrada y una consulta sin cambios. En una segunda iteración, añadir referencias de elementos con caducidad por navegación y acciones con los permisos del chat.
