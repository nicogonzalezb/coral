# Modelos de conexión con Matías para empresas nuevas

Issue #93, parte del épico #92. Estado: **decidido** el 30 dic 2026 (ver [la decisión](#decisión-tomada-por-nicolas-30-dic-2026)). Este documento no cambia código; la implementación corresponde a #94 y #95.

## Fuentes y marcas

| Marca | Significado |
|-------|-------------|
| **(O)** | Oficial: documentación de Matías |
| **(I)** | Inferido: conclusión o propuesta de diseño de coral |
| **(N)** | No documentado en las fuentes consultadas |

Las notas de `docs/matias/` usan además **S** (verificado en pruebas previas) y **C** (fuentes que se contradicen). No son documentación oficial de Matías; si difieren, gana la oficial.

- [docs/matias/autenticacion/README.md](matias/autenticacion/README.md), con sus [endpoints](matias/autenticacion/endpoints.md) y [errores](matias/autenticacion/errores-y-reintentos.md).
- [docs/matias/empresa-configuracion/README.md](matias/empresa-configuracion/README.md), [endpoints.md](matias/empresa-configuracion/endpoints.md) y [errores-y-reintentos.md](matias/empresa-configuracion/errores-y-reintentos.md).
- [docs/matias/sandbox/README.md](matias/sandbox/README.md).
- [docs/matias/administracion/README.md](matias/administracion/README.md) y [endpoints.md](matias/administracion/endpoints.md).
- [docs/matias/maticerts/README.md](matias/maticerts/README.md).
- [docs/architecture.md](architecture.md).
- Guía oficial de empresa y clientes, citada como **CM**: [docs.matias-api.com/docs/endpoints/company.md](https://docs.matias-api.com/docs/endpoints/company.md), consultada el 2026-12-30.

## Flujo actual

Este es el comportamiento del código antes de implementar la decisión.

1. Se crea la empresa en coral sin ninguna credencial de Matías.
2. Un administrador obtiene un token en su propia cuenta de Matías y lo pega en la pantalla «Token Matías».
3. El backend comprueba que el ambiente del token coincida con el de la empresa. En producción consulta además el titular y exige que su NIT sea el de la empresa. En sandbox no lo verifica.
4. El token se guarda cifrado con AES-256-GCM en `secretos_empresa`, tipo `matias_token`. La clave de cifrado viene de `CORAL_SECRETS_KEY`. El token nunca se devuelve.
5. La columna `empresas.matias_client_uuid` ya existe. Si tiene valor, el adaptador añade `?client_uuid=` a las rutas privadas. Ningún flujo de creación de empresas la llena.
6. El token no se puede eliminar mientras haya facturas en curso (`submitting` o `unknown`).

## Modelo A: cuenta propia

Cada empresa tiene su cuenta en Matías y entrega su token a coral.

| Paso | Detalle | Marca |
|------|---------|-------|
| Alta | `POST /register` o portal; crea un usuario `DEVELOPER` y su empresa. No devuelve token | (O) |
| Verificación | El correo debe verificarse antes de `POST /auth/login` | (O) |
| Token | Se recomienda un PAT creado con `POST /tokens` para uso entre servidores | (O) |
| Entrega a coral | El administrador pega el token; coral lo cifra y lo usa sin `client_uuid` | (I), comportamiento actual |

## Modelo B: Casa de Software

Una cuenta principal crea una subcuenta por cada empresa y opera en su nombre.

### Alta y operación

| Paso | Detalle | Marca |
|------|---------|-------|
| 1 | La cuenta principal es un usuario `DEVELOPER`. **Solo un `DEVELOPER` puede crear subcuentas** (403 en otro caso) | (O) CM |
| 2 | `GET /company` entrega el `uuid` de la empresa principal | (O) |
| 3 | `POST /company/{uuid}/customer`, donde `{uuid}` es el de la **empresa principal**, con cuerpo JSON plano | (O) |
| 4 | La respuesta es 200; `dataRecords.uuid` se guarda como `matias_client_uuid` | (O) CM |
| 5 | Emisión y configuración: token principal más `?client_uuid=<uuid de la subcuenta>` | (O) |

Campos obligatorios del alta (O): `first_name`, `last_name`, `company_name`, `email`, `password`, `password_confirmation` y `dni` (NIT sin DV, solo dígitos). El correo y el NIT no pueden estar ya registrados en Matías. El alta es transaccional: si algo falla, no se crea nada (CM).

Ejemplo con datos ficticios:

```json
{
  "first_name": "Nombre",
  "last_name": "Apellido",
  "company_name": "Empresa Ejemplo SAS",
  "email": "correo@example.com",
  "password": "CLAVE_ALEATORIA_GENERADA",
  "password_confirmation": "CLAVE_ALEATORIA_GENERADA",
  "dni": "900000001"
}
```

La subcuenta queda con usuario `CLIENT` y correo ya verificado, sin recibir ningún correo (O).

### Regla crítica de `client_uuid`

En **todas las rutas `/company/customers*`** está prohibido enviar `client_uuid` o `companyId`, en la query o en el cuerpo. Quien actúa es la Casa de Software por su token y el cliente va en el `{uuid}` de la ruta. Enviarlos puede hacer fallar la operación o **aplicarla sobre otra empresa** (O).

### Errores de `client_uuid`

| HTTP | Causa | Marca |
|------|-------|-------|
| 403 | Relación inactiva o sin permiso sobre la subcuenta | (O) |
| 404 | `client_uuid` inexistente | (O) |
| 500 | Se envió el `id` numérico en lugar del `uuid` | (O) |

### Errores del alta

| HTTP | Causa | Marca |
|------|-------|-------|
| 422 | Faltan campos, NIT o correo mal formados o ya registrados, contraseña inválida | (O) CM |
| 403 | No es `DEVELOPER`, `{uuid}` no es la empresa propia, empresa inactiva o plan FREE en producción | (O) CM |
| 404 | Empresa principal o usuario titular inexistente | (O) CM |
| 400 | Restricción de integridad en los datos | (O) CM |
| 429 | Límite de 90 solicitudes por minuto | (O) |
| 500 | Error interno al guardar; incluye `reference` | (O) CM |

No se documenta una clave de idempotencia para el alta (N).

### Tokens de la subcuenta

Las rutas `/tokens/*` aceptan `client_uuid` para listar, crear y revocar tokens del usuario de la subcuenta (O). La subcuenta también puede iniciar sesión por sí misma (O). Coral no necesita ningún token de subcuenta en este modelo (I).

## Alternativa C: combinación

Casa de Software por defecto cuando la instalación configura `CORAL_MATIAS_CASA_SOFTWARE_TOKEN`; token propio como respaldo para instalaciones self-hosted y para empresas que ya lo tenían guardado. Todo lo de esta sección es diseño de coral (I).

| Situación de la empresa | Credencial | `client_uuid` |
|-------------------------|------------|---------------|
| Tiene token propio guardado | Token propio | El que ya tenga, como hoy |
| Sin token propio, con subcuenta creada por la plataforma y variable configurada | Token de plataforma | Obligatorio |
| Sin token propio y sin variable | Ninguna: se pide el token, como hoy | — |

Reglas necesarias:

- El token de plataforma **nunca** se usa sin `client_uuid` para operar por una empresa: sin él se actuaría como la empresa principal.
- Las empresas existentes no se migran automáticamente.
- El origen del `matias_client_uuid` debe quedar registrado. Un token propio pegado sobre una subcuenta de la plataforma, combinado con ese `uuid`, se espera que falle con 403; #94 debe resolver ese cambio de modo de forma explícita.
- Cambiar de modo se bloquea mientras haya facturas en `submitting` o `unknown`.
- Si la empresa que instala coral es la propia Casa de Software, no puede ser subcuenta de sí misma (su NIT ya está registrado): usa token propio.

## Comparación

| Criterio | A: cuenta propia | B: Casa de Software | C: combinación |
|----------|------------------|---------------------|----------------|
| Alta de empresa | Manual: registro, verificación y token | Automática | Automática donde hay plataforma |
| Ventajas | Credencial aislada por empresa; la empresa controla su plan | Sin pegar tokens; una sola credencial que rotar; cuotas centralizadas | Automatiza sin romper lo existente ni excluir self-hosted |
| Desventajas | Fricción; cada empresa vigila su token | Una sola credencial alcanza todas las subcuentas; punto único de falla; el consumo lo paga la principal | Dos caminos que probar |
| Quién paga documentos (I) | Cada empresa | La Casa de Software | Según el modo |
| Límite de 90 solicitudes/min | Por usuario autenticado (O) | Compartido por todas las empresas (I) | Según el modo |

### Costos y cuotas

| Dato | Valor | Marca |
|------|-------|-------|
| Sandbox tras `POST /register` | Gratuito, **5.000 documentos por 1 año** | (O) |
| Subcuenta nueva | Plan **FREE de 100 documentos por 1 año**, también en sandbox | (O) |
| Consumo de una subcuenta vinculada | Ese FREE **no** es su límite: cada documento se descuenta de la suscripción activa de la Casa de Software, o de la cuota que se le asigne | (O) CM |
| Alta de subcuentas en producción | La empresa principal **no puede estar en FREE** (403). En sandbox no aplica esta restricción | (O) |
| Asignación de cuotas | `POST /memberships/quotas`, con `client_uuid`; reemplaza, no suma | (O) |
| Cuotas con principal en FREE | No permitidas | (O) |
| Cupo agotado | 402 al emitir | (O) |
| Precio de planes, de documentos o de la Casa de Software | **No documentado** | (N) |
| Precio de certificados | **No documentado** en las notas; `GET /pricing` de MATICERTS exige token propio | (N) |
| Límite de subcuentas por cuenta principal | **No documentado** | (N) |

Sin cuota asignada, una sola empresa puede agotar la bolsa de todas (I). La política de cuotas pertenece a #49.

### Sandbox y producción

- Las cuentas y los tokens de sandbox y producción son independientes (O).
- El sandbox usa `https://sandbox-api.matias-api.com/api/ubl2.1`; la URL de producción se entrega al contratar (O). Coral la toma de `CORAL_MATIAS_URL_PRODUCCION`.
- El contenido del token no identifica el ambiente (I).
- El token de plataforma y cada `matias_client_uuid` pertenecen a un solo ambiente (I). Pasar una empresa de habilitación a producción exige otra subcuenta, creada con la credencial de producción.
- Una sola variable de token sirve a un solo ambiente por despliegue (I). #94 debe declarar cuál es y rechazar el aprovisionamiento de empresas del otro.

### Vencimiento y revocación de tokens

| Aspecto | Detalle | Marca |
|---------|---------|-------|
| Vigencia del PAT | 90 días por defecto; `expires_in_days` de 1 a 365 | (O) |
| Creación | Máximo 10 por usuario al día (429) | (O) |
| Revocación | `DELETE /tokens/{id}` o `POST /tokens/revoke-all`; efecto inmediato | (O) |
| Lectura del valor | Solo al crearlo | (O) |
| Renovación automática o refresh token | No documentados | (N) |

En Casa de Software, el vencimiento o la revocación del token de plataforma detiene a **todas** las empresas a la vez (I). La instalación necesita un procedimiento de rotación: crear el nuevo PAT, actualizar la variable, reiniciar, verificar y revocar el anterior (I).

### Certificados

- Hay un certificado activo por empresa y el titular del `.p12` debe coincidir con su NIT (O). Se administra por subcuenta con `?client_uuid=` (O).
- El sandbox asigna un certificado de prueba al registrar una cuenta; producción lo bloquea (O). Si las subcuentas lo reciben igual: no documentado (N).
- **MATICERTS** es una API aparte, con token propio; comprar un cupo allí no registra el certificado en la facturación ni da suscripción documental.
- Los cupos de certificado incluidos en planes no aplican en sandbox ni a subcuentas; la Casa de Software pagada desde 10.000 documentos recibe 1, solo en la primera compra pagada (O). Para cada empresa hay que prever su propio certificado (I).

### Baja y reactivación de clientes

| Operación | Efecto | Marca |
|-----------|--------|-------|
| `DELETE /company/customers/{uuid}` | Deshabilita la relación; no borra empresa, usuario ni suscripción. Idempotente | (O) |
| `POST /company/customers/{uuid}/enable` | Reactiva la relación y, si estaba inactiva, la empresa del cliente | (O) |
| `GET /company/customers?is_active=0` | Lista las deshabilitadas | (O) |
| Borrado definitivo de una subcuenta | No documentado | (N) |

Tras la baja, operar con ese `client_uuid` devuelve 403 (O). La baja no revoca los tokens propios que la subcuenta haya creado (I, por tratarse solo de la relación).

## Instalación de una empresa por despliegue

[docs/architecture.md](architecture.md) establece que coral se instala para una sola empresa emisora y que ese límite es una regla, con `empresa_id` en todas las entidades desde el inicio (I, decisión de coral).

- **Instalación operada por quien es titular de la Casa de Software:** configura la variable y la empresa se aprovisiona sola.
- **Instalación self-hosted de un tercero:** usa token propio. Un tercero con su propia Casa de Software puede configurar su propio token de plataforma.
- **Nunca se entrega el token de Casa de Software a un tercero.** Quien controla el servidor puede leer la variable y con ella alcanzar todas las subcuentas. Por eso no se distribuye en el repo, la imagen del contenedor, los scripts de instalación ni la documentación.

## Versión alojada multiempresa (otro repositorio)

Según [docs/architecture.md](architecture.md), la versión alojada vive en otro repositorio, reutiliza `coral-domain` y `coral-infra` y añade la capa multiempresa. Esa capa **no** entra en este repo.

Allí el modelo Casa de Software encaja de forma natural, con exigencias adicionales (I):

- El NIT que escribe un usuario no prueba que sea su titular. Nunca se entrega una subcuenta existente solo porque el NIT coincide.
- Cuotas por cliente, control de concurrencia y reparto del límite de 90 solicitudes entre empresas e instancias.
- Alta, baja y reactivación gestionadas por la plataforma, con auditoría.

En este repo, el adaptador de `crates/infra` debe ser reutilizable desde allí sin asumir una sola empresa (I).

## Seguridad

Requisitos obligatorios para cualquier modelo:

- Todo secreto guardado en la base se cifra con **AES-256-GCM**, con la llave fuera de la base.
- La credencial de plataforma vive solo en el entorno del servidor. No se copia a `secretos_empresa`, no se escribe en archivos versionados y no se inventa en ejemplos.
- Toda tabla y consulta de empresa usa **`empresa_id`** y **RLS**, incluido el estado de aprovisionamiento.
- Todo acceso a Matías pasa por el **adaptador en `crates/infra`**.
- El token **nunca** se expone al **frontend**, al **MCP** ni a los **logs**, respuestas de API o mensajes de error. Tampoco la contraseña generada para la subcuenta.
- El `matias_client_uuid` se excluye de las respuestas públicas y no se acepta desde el cliente: lo determina el servidor a partir de la empresa autorizada.
- El cliente HTTP no sigue redirecciones con `Authorization` y envía `Accept: application/json`.
- No se registran cuerpos crudos de respuestas de clientes: el listado trae datos de **todas** las subcuentas. El adaptador solo conserva la que coincide.
- Los logs registran `empresa_id`, operación, estado HTTP, `reference` e intentos.

## Decisión tomada por Nicolas (30 dic 2026)

Registrada a las 23:06 COT: coral adopta el modelo **Casa de Software**, 100 % automático para empresas nuevas. Al crear una empresa, coral usa el token de plataforma para crear la subcuenta, guarda `matias_client_uuid` y opera con ese token y `?client_uuid=`, sin pedirle al usuario un token. Se mantiene el token propio cifrado como respaldo para instalaciones self-hosted y empresas que ya lo tenían.

### Credencial de plataforma

| Variable | Uso | Obligatoria |
|----------|-----|-------------|
| `CORAL_MATIAS_CASA_SOFTWARE_TOKEN` | Token de la cuenta Casa de Software. Activa el aprovisionamiento automático | Solo para este modelo |
| `CORAL_MATIAS_CASA_SOFTWARE_COMPANY_UUID` | `uuid` de la empresa principal. Si falta, se obtiene con `GET /company` y se cachea en memoria | No |

[docs/architecture.md](architecture.md) dice que las credenciales del proveedor se guardan cifradas en la base. La credencial de plataforma es un secreto de instalación y no de empresa, así que vive en el entorno. #94 debe dejar esa excepción escrita en la arquitectura.

### Creación idempotente y segura ante caídas

Diseño propuesto para #94 (I). La llamada a Matías y la base de coral no comparten transacción, así que la intención se guarda **antes** y el resultado **después**.

Se guarda un registro de aprovisionamiento único por `empresa_id` y ambiente, con RLS: estado, NIT y correo enviados, `client_uuid`, número de intentos, `reference` y fechas. No guarda el token ni la contraseña.

| Estado | Significado |
|--------|-------------|
| `pendiente` | La empresa existe en coral; no se ha llamado a Matías |
| `en_curso` | Se confirmó en la base antes de llamar |
| `incierto` | No se sabe si Matías creó la subcuenta |
| `creado` | `matias_client_uuid` guardado |
| `rechazado` | Matías confirmó que no creó nada |
| `revision_manual` | La reconciliación no puede decidir sola |

1. Crear la empresa y el registro `pendiente` en la misma transacción.
2. Tomar el registro de forma exclusiva, pasar a `en_curso` y **confirmar** la transacción. No se mantiene una transacción abierta durante la llamada HTTP.
3. Llamar a `POST /company/{uuid}/customer` con una contraseña aleatoria que no se conserva.
4. Con 200 y `uuid`: en una sola transacción, guardar `matias_client_uuid` y marcar `creado`.
5. Con 400, 401, 403, 404, 422 o 429: marcar `rechazado` con el motivo. Se puede reintentar tras corregir; con 429, tras la espera indicada.
6. Con timeout, error de red, 500 u otro 5xx, redirección o respuesta ilegible: marcar `incierto`. **No repetir el POST.**
7. Al reiniciar, todo registro `en_curso` abandonado se trata como `incierto`.

**Reconciliación** de un registro `incierto` o de un 422 «El NIT ya existe»:

1. `GET /company/customers?search=<NIT>` con `is_active=1` y después con `is_active=0`, recorriendo todas las páginas, sin `client_uuid` ni `companyId`. `search` hace coincidencia parcial (O, CM).
2. Aceptar solo un resultado cuyo `dni` sea exactamente el NIT **y** cuyo `email` sea el guardado antes del intento.
3. Si hay una coincidencia exacta y activa: guardar su `uuid` y marcar `creado`.
4. Si el NIT coincide pero el correo no, la relación está deshabilitada o hay varias: `revision_manual`. No se adopta ni se reactiva automáticamente.
5. Si la consulta falla: seguir en `incierto`.
6. Si la consulta completa no encuentra nada: volver a `pendiente` y permitir un nuevo intento, tras un tiempo de espera y con un máximo de intentos. Cuánto tarda una subcuenta nueva en aparecer no está documentado (N).

El control de «El NIT ya existe» de Matías es una segunda barrera contra duplicados (O, CM), no un sustituto de este estado.

Mientras el registro no esté en `creado`, la empresa existe en coral pero no puede emitir, y la interfaz informa el estado sin detalles internos.

### Pendientes para #94 y #95

- Declarar el ambiente del token de plataforma (por ejemplo, con una variable adicional).
- Definir el correo de la subcuenta. Si el del administrador ya tiene cuenta en Matías, el alta devuelve 422.
- Definir nombre y apellido del usuario de la subcuenta a partir de datos que coral tenga.
- Definir la política de cuotas por empresa (#49).
- Definir qué hace coral con la subcuenta al dar de baja una empresa (#41).
- Verificar en sandbox, con datos ficticios y autorización, el alta, la reconciliación y la asignación de certificado y resoluciones de una subcuenta.
- Confirmar con Matías precios, límite de subcuentas y URL de producción.
