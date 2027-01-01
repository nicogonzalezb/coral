# Almacenamiento del logo de la empresa

Issue #86, parte de #85. Estado: **decidido**: el logo se guarda en PostgreSQL (`bytea`).

## Necesidad

Coral recibe el logo desde la creación de la empresa, antes de que haya un token de Matías. El frontend se sirve aparte y el disco del contenedor puede perderse en un redespliegue, así que el archivo no puede vivir solo ahí.

## Alternativas

| Opción | A favor | En contra |
|---|---|---|
| **PostgreSQL (`bytea`)** | Sin servicios ni credenciales nuevos; se respalda con la base; RLS, auditoría y cambio del logo en una misma transacción | La base crece hasta 1 MiB por empresa y cada lectura pasa por el backend |
| Almacenamiento de objetos | Adecuado para archivos grandes o numerosos y para servir por CDN | Otro servicio, credenciales y respaldo por instalación; permisos fuera de RLS; puede quedar desincronizado con la base |
| Matías como único almacén | Es quien usa el logo en la representación gráfica | Exige conexión previa con Matías; ata un dato propio a un proveedor reemplazable; una falla suya impediría subirlo o verlo |

## Motivo

Es un solo archivo pequeño por empresa. PostgreSQL cumple con `docs/architecture.md` (datos de empresa en la base y PostgreSQL estándar) sin sumar nada a la instalación. Convendría revisar la decisión si coral guardara muchos archivos o archivos grandes.

Enviar el logo a Matías (#30) queda fuera de este cambio; cuando se haga, PostgreSQL sigue siendo la fuente y Matías recibe una copia.

## Implementación

- Tabla `logos_empresa` (migración `0012_logo_empresa.sql`): una fila por empresa, con `empresa_id`, `tipo_mime`, `contenido` y `actualizado_en`. RLS habilitado y forzado. La base también limita el tipo y el tamaño.
- `coral_app` puede leer, insertar y borrar, y solo actualiza `tipo_mime`, `contenido` y `actualizado_en`.
- El tipo se obtiene del contenido del archivo, nunca del nombre ni del `Content-Type` recibido.
- Endpoints, errores y relación con `logo_url`: [arquitectura-mcp.md](arquitectura-mcp.md#logo-de-la-empresa).

## Validación del archivo

Antes de abrir la transacción, el servidor revisa la estructura y decodifica la imagen completa. Si algo falla, responde `logo_format_not_allowed`, conserva el logo anterior y no registra auditoría de reemplazo.

**1. Estructura.** El tipo sale de la firma y se recorre el archivo de principio a fin:

| Formato | Se exige |
|---|---|
| PNG | Firma; bloques con longitud y CRC correctos; `IHDR` primero, con color y profundidad válidos; paleta cuando el color es indexado; al menos un `IDAT` con datos, y todos seguidos; `IEND` al final. Se rechazan bloques críticos desconocidos y PNG animados (APNG) |
| JPEG | Firma; marcadores conocidos y segmentos con longitud coherente; un solo cuadro (SOF) secuencial o progresivo de 8 bits; tablas de cuantización y Huffman completas, no vacías, antes del primer barrido; al menos un barrido (SOS) con datos; marcador EOI al final |

No puede haber datos después del final. Un JPEG de cámara con datos añadidos tras el EOI se rechaza; basta exportarlo de nuevo.

**2. Decodificación.** Se decodifican todos los píxeles y se descarta el resultado; se guarda el archivo original.

| Formato | Biblioteca | Qué detecta |
|---|---|---|
| PNG | `png` | `IDAT` que no se descomprime, filas faltantes, filtros inválidos y suma Adler-32 incorrecta |
| JPEG | `zune-jpeg` en modo estricto | Códigos Huffman inválidos, tablas faltantes y barridos que terminan antes de cubrir la imagen |

Se eligió `zune-jpeg` y no `jpeg-decoder` porque este último completa con ceros los barridos truncados y los da por válidos.

**Límites:**

- Archivo de hasta 1 MiB y lados de 1 a 4096 píxeles, comprobados antes de decodificar.
- PNG: se lee fila por fila, con un límite de 1 MiB para las reservas del decodificador. Los textos y perfiles de color comprimidos no se descomprimen.
- JPEG: hasta 4 × 4096 × 4096 muestras (64 MiB) de salida y 32 barridos. Un progresivo necesita además hasta 128 MiB de coeficientes.
- El servidor comprueba la empresa y el rol de administrador antes de recibir el archivo, y otra vez en la transacción que lo guarda.
- Se recibe y decodifica un logo a la vez por proceso, fuera de los hilos que atienden peticiones. Si hay otro en curso, responde 429 `logo_busy` sin leer el archivo.
- El archivo tiene 30 segundos para llegar; después se libera el turno y se responde 408 `logo_upload_timeout`.

La lectura (`GET`) solo repite la revisión de estructura, porque el contenido ya se decodificó al guardarlo.

**Límite conocido:** JPEG no lleva suma de verificación. Si los datos de imagen se alteran y siguen siendo códigos válidos, el archivo se acepta y la imagen se ve distinta. En un JPEG progresivo, el barrido base debe estar completo, pero un barrido de detalle dañado o truncado puede aceptarse: la imagen se abre con menos calidad o con defectos.

## Auditoría

- `logo.guardado`, `logo.reemplazado`, `logo.eliminado` y `logo.consultado` se registran en la misma transacción que la operación, con empresa, actor, tipo y tamaño, nunca la imagen. Si no se puede auditar una consulta, no se entrega el logo.
- Consultar o borrar cuando no hay logo no crea auditoría, porque no se entregó ni cambió ningún dato; queda en el log con `existia = false`. Los accesos denegados tampoco crean auditoría.
