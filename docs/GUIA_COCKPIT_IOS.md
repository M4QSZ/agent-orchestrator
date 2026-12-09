# Usar Cockpit en iPhone o iPad

Cockpit compila y publica automáticamente la **app nativa `Cockpit-iOS.ipa`** en [GitHub Releases](https://github.com/M4QSZ/agent-orchestrator/releases) (iOS / iPadOS 16+), con escáner QR, cifrado E2EE LAN/4G, Keychain y Voz en Vivo. También puedes conectarte al instante desde **Safari** sin instalar nada o compilar con Xcode en Mac ([instrucciones de compilación](../ios/README.md)).

## Opción 1 (Recomendada): instalar `Cockpit-iOS.ipa` gratis (Windows o Mac)

No necesitas cuenta Apple Developer de pago: sirve cualquier Apple ID gratuito.

### Con Sideloadly (Windows o Mac, 2 minutos)
1. Descarga **`Cockpit-iOS.ipa`** desde el último [Release de GitHub](https://github.com/M4QSZ/agent-orchestrator/releases/latest) e instala [Sideloadly](https://sideloadly.io/). *(En Windows, instala también las versiones web de iTunes e iCloud enlazadas en la página de Sideloadly, no las de Microsoft Store).*
2. Conecta y desbloquea tu iPhone/iPad por USB y pulsa **Confiar**.
3. En Sideloadly, elige tu dispositivo, arrastra `Cockpit-iOS.ipa`, escribe tu Apple ID gratuito y pulsa **Start**.
4. **Solo la primera vez en tu iPhone/iPad:**
   - Abre **Ajustes → General → VPN y gestión de dispositivos** y pulsa **Confiar** en tu cuenta de Apple.
   - Abre **Ajustes → Privacidad y seguridad → Modo de desarrollador**, actívalo y reinicia.
5. Abre Cockpit en tu ordenador (**EQUIPOS → Este equipo → Generar QR**), abre Cockpit en tu iPhone/iPad y escanea el QR en la misma Wi-Fi.

> **Renovación cada 7 días:** activa **Wi-Fi Refresh** en Sideloadly para que renueve automáticamente al compartir Wi-Fi con tu PC.

### Con SideStore o AltStore (renovar sin PC)
Si ya usas SideStore o AltStore en tu iPhone:
1. Descarga `Cockpit-iOS.ipa` directamente en Safari (se guarda en **Archivos**).
2. Abre SideStore / AltStore → **My Apps** → **`+`** → selecciona `Cockpit-iOS.ipa`.
3. Abre Cockpit y escanea el QR de tu PC.

## Opción 2: conexión por Safari en la misma Wi‑Fi (sin instalar `.ipa`)

Necesitas el iPhone y el PC/Mac con Cockpit conectados a la misma red Wi‑Fi.

1. Abre Cockpit en el ordenador.
2. En la barra lateral, abre **EQUIPOS → Este equipo** y pulsa **Generar QR**. Deja esa ventana abierta: el código dura **120 segundos**.
3. En **Red avanzada**, busca la dirección **Wi-Fi** del ordenador. Ábrela en Safari en el iPhone. Por ejemplo, `http://192.168.1.50:47823`.
4. Para añadir un icono, toca **Compartir → Añadir a pantalla de inicio**. Si aparece **Abrir como app web**, actívalo. Toca **Añadir** y abre Cockpit desde el icono.
5. Introduce el código de 8 dígitos que aparece junto al QR. Puedes ponerle un nombre como `iPhone`. Toca **Emparejar**.

Si falla la conexión, comprueba que ambos dispositivos estén en la misma Wi‑Fi, que Cockpit siga abierto y que el código no haya caducado. Genera otro QR si hace falta. Las redes de invitados pueden impedir la comunicación entre dispositivos.

**Nota sobre el QR:** el QR de Cockpit contiene un enlace de emparejamiento para sus clientes. Si la cámara del iPhone no abre Cockpit, continúa con Safari: abre la dirección local y escribe el código manualmente.

## Opción B: usar el iPhone desde otra red o con datos móviles

Para acceder fuera de la Wi‑Fi hace falta un **Relay 4G**. En Cockpit, en **EQUIPOS → Este equipo**, pulsa **Activar 4G**. El relay administrado requiere una licencia Cockpit Cloud/Pro; también se puede configurar un Cloudflare Worker propio. Cuando el estado indique que el relay está listo, usa el enlace HTTPS del relay en Safari y empareja con el código de 8 dígitos como en los pasos anteriores. Si el enlace no abre o no aparece como listo, pulsa **Probar 4G** en Cockpit.

El relay no se configura en el iPhone: se configura en el ordenador que aloja Cockpit. Mantén ese ordenador encendido para usar la conexión remota.

## Permisos y seguridad

- El emparejamiento normal empieza en **solo lectura**. Conserva ese ajuste salvo que necesites conceder más permisos a ese teléfono.
- Trata el código y el enlace de emparejamiento como credenciales: no los publiques ni los compartas con personas no autorizadas. El código caduca a los 120 segundos.
- En la conexión Wi‑Fi, usa únicamente una red de confianza. Para 4G usa el relay HTTPS de Cockpit; no abras el puerto `47823` al Internet público ni configures un reenvío de puertos en el router.
- La PWA necesita que el ordenador anfitrión y la red estén disponibles; no es un cliente offline.
- Las notificaciones son opcionales. Si Safari las solicita, puedes aceptarlas o rechazarlas; el acceso básico y el chat no dependen de ellas.

## Si no aparece «Añadir a pantalla de inicio»

Abre la página directamente en Safari, pulsa **Compartir**, baja por las acciones y elige **Añadir a pantalla de inicio**. Si no aparece, pulsa **Editar acciones** al final de la lista y añádela. Apple documenta este flujo y la opción **Abrir como app web** en su [guía para iPhone](https://support.apple.com/es-mx/guide/iphone/iphea86e5236/ios).

## Qué se verificó en Cockpit

La app incluye un cliente web móvil en `crates/runtime/src/web_client.html`, lo sirve el servidor remoto en el puerto `47823` y acepta el código de emparejamiento de 8 dígitos. La pantalla **Este equipo** muestra el QR, el código, el estado Wi‑Fi/4G y los controles del relay. La documentación oficial de Apple describe cómo añadir una web a la pantalla de inicio; el acceso remoto depende de la configuración de Cockpit indicada arriba.
