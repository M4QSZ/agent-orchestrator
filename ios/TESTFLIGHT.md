# Distribuir Cockpit para iPhone y iPad con TestFlight

TestFlight permite instalar la app nativa desde un iPhone o iPad con un enlace. GitHub Actions usa un runner macOS con Xcode para compilar, firmar y subir la app. Puedes gestionar la publicación desde Windows. [TestFlight](https://developer.apple.com/testflight/)

## Preparar la cuenta y la firma

1. Activa una membresía de Apple Developer Program y acepta los acuerdos de App Store Connect. Registra un App ID explícito y crea el registro iOS de Cockpit con ese identificador. El proyecto usa `com.cockpit.mobile` por defecto. La compilación de distribución toma el identificador del perfil y admite otro si este ya está ocupado. [Membresía](https://developer.apple.com/programs/) · [Crear el registro de la app](https://developer.apple.com/help/app-store-connect/create-an-app-record/add-a-new-app/)
2. Emite un certificado **Apple Distribution** y crea un perfil de tipo **App Store Connect** para ese App ID y ese certificado. Descarga el perfil `.mobileprovision` y exporta el certificado junto a su clave privada a un `.p12` con contraseña. [Perfil de distribución](https://developer.apple.com/help/account/provisioning-profiles/create-an-app-store-provisioning-profile/)
3. Desde **App Store Connect → Users and Access → Integrations → App Store Connect API**, genera una clave de equipo con rol **Developer** para la subida. Guarda el archivo `.p8`, su **Key ID** y el **Issuer ID**. [Claves de la API](https://developer.apple.com/documentation/appstoreconnectapi/creating-api-keys-for-app-store-connect-api)

Si preparas el certificado desde Windows, genera una clave privada RSA y una solicitud CSR con OpenSSL en una carpeta privada fuera del repositorio. Sustituye `TU NOMBRE` por el nombre del titular o de la organización.

```powershell
openssl req -new -newkey rsa:2048 -noenc -keyout distribution.key -out distribution.csr -subj '/CN=TU NOMBRE'
```

Carga `distribution.csr` al emitir el certificado **Apple Distribution**. Guarda el certificado descargado como `distribution.cer`. Descarga también el certificado intermedio **Worldwide Developer Relations G3** de Apple como `AppleWWDRCAG3.cer`. Ejecuta estos comandos en la misma carpeta e introduce una contraseña para el `.p12`. [Certificados de Apple](https://www.apple.com/certificateauthority/)

```powershell
openssl x509 -inform DER -in distribution.cer -out distribution.pem
openssl x509 -inform DER -in AppleWWDRCAG3.cer -out AppleWWDRCAG3.pem
openssl pkcs12 -export -inkey distribution.key -in distribution.pem -certfile AppleWWDRCAG3.pem -out distribution.p12 -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1
```

## Subir una compilación

En **GitHub → Settings → Secrets and variables → Actions**, crea estos secretos del repositorio. Base64 facilita guardar los archivos binarios como texto. Los valores van en GitHub Secrets y los archivos de firma se conservan en privado.

| Secreto | Valor |
| --- | --- |
| `IOS_DISTRIBUTION_P12_BASE64` | Certificado `.p12` en base64 |
| `IOS_DISTRIBUTION_P12_PASSWORD` | Contraseña del `.p12` |
| `IOS_PROVISIONING_PROFILE_BASE64` | Perfil `.mobileprovision` en base64 |
| `APP_STORE_CONNECT_KEY_ID` | Key ID de la API |
| `APP_STORE_CONNECT_ISSUER_ID` | Issuer ID de la API |
| `APP_STORE_CONNECT_PRIVATE_KEY` | Contenido completo del archivo `.p8` |

En PowerShell, ejecuta cada línea por separado y pega su resultado del portapapeles en el secreto correspondiente antes de ejecutar la siguiente. Sustituye `Cockpit.mobileprovision` por el nombre del perfil descargado.

```powershell
[Convert]::ToBase64String([IO.File]::ReadAllBytes((Resolve-Path 'distribution.p12').Path)) | Set-Clipboard
[Convert]::ToBase64String([IO.File]::ReadAllBytes((Resolve-Path 'Cockpit.mobileprovision').Path)) | Set-Clipboard
```

Abre **GitHub → Actions → iOS TestFlight → Run workflow**. Con `upload` desactivado, el flujo comprueba que se puede generar un archivo de Xcode para dispositivos físicos sin usar los secretos. Para subirlo, activa `upload` e introduce un `build_number` superior al último de esa versión en App Store Connect. La subida deja la compilación disponible para procesar en App Store Connect. [Subir compilaciones](https://developer.apple.com/help/app-store-connect/manage-builds/upload-builds/)

## Publicar el enlace de instalación

1. En App Store Connect, abre **Cockpit → TestFlight** y selecciona la compilación procesada. Si aparece una pregunta sobre cifrado, completa el cuestionario según el uso de CryptoKit y el protocolo Mesh de Cockpit. [Cumplimiento de exportación](https://developer.apple.com/help/app-store-connect/manage-app-information/overview-of-export-compliance/)
2. Crea un grupo interno y prueba la instalación, el emparejamiento y el envío de un mensaje en un iPhone. Crea el grupo externo, agrega la compilación y envíala a revisión. Incluye instrucciones para que Apple pueda acceder al flujo de emparejamiento y probarlo. [Pruebas en dispositivos](https://developer.apple.com/help/app-review/before-submitting-for-review/test-compatible-devices/)
3. Cuando Apple apruebe la primera compilación externa, activa **Create Public Link** en el grupo. Usa ese enlace para el botón **Instalar con TestFlight** en la web de Cockpit. [Invitar a testers externos](https://developer.apple.com/help/app-store-connect/test-a-beta-version/invite-external-testers/)

Quien instale Cockpit abre el enlace desde su iPhone o iPad, instala TestFlight si hace falta y pulsa **Instalar**. En Cockpit puede escanear el QR generado por la app de escritorio en **Equipos → Este equipo**.

Para el lanzamiento estable, completa la ficha de Cockpit y envía una versión a revisión de App Store. Una vez publicada, enlaza su ficha desde la web. [Publicación en App Store](https://developer.apple.com/help/app-store-connect/manage-your-apps-availability/overview-of-publishing-your-app-on-the-app-store/)
