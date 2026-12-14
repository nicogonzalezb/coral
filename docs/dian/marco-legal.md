# Marco legal DIAN para coral

> Investigación del 2026-12-14. Verificación contra el normograma DIAN, vía Croma (`CUSTOM_CROMA_DIAN_DOCTRINA_*`), el mismo día. Esto no es asesoría legal.

## Tags de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Verificado en el texto oficial (normograma DIAN o dian.gov.co) |
| **S** | Solo fuente secundaria (blogs de software contable o de consultoras) |
| **P** | Pendiente de verificar con un abogado tributario o con la DIAN |

## La DIAN no aprueba software

La DIAN no certifica código. Habilita a **personas** (naturales o jurídicas) en un modo de operación:

1. Solución gratuita de la DIAN.
2. Software propio o adquirido.
3. Software de un proveedor tecnológico (PT) habilitado.

coral necesita cumplir el anexo técnico. La habilitación la obtiene la empresa que factura o, en la ruta B, la sociedad que opera coral como PT.

## Norma marco: Resolución Única 000227 de 2025

- Fecha: 23 de septiembre de 2025. Publicada en el Diario Oficial 53.254 del 25 de septiembre de 2025. **O**
- Compila todas las resoluciones DIAN. El **Título 5 de la Parte 1** regula el sistema de factura electrónica. **O**
- Cada artículo compilado cita su origen, por ejemplo "(Artículo 55, Resolución 165 de 2023)". **O**
- La Res. 000042 de 2020 está **derogada** (por el art. 70 de la Res. 000165/2023). No citarla como vigente. **O**
- Fuente: [Res. 227/2025](https://normograma.dian.gov.co/dian/compilacion/docs/resolucion_dian_0227_2025.htm)

## Rutas posibles

```
                         coral
                           │
       ┌───────────────────┼────────────────────┐
  Ruta A: hoy          Ruta A2: futuro       Ruta B: coral como
  (vía Matías)         (directo a DIAN)      proveedor tecnológico
       │                   │                     │
  Modo "PT":           Modo "desarrollo      La sociedad que opera
  cada empresa         adquirido": cada      coral pide habilitación
  elige a Matías       empresa instala       como PT (5 años)
                       coral y lo registra
```

### Qué es "desarrollo adquirido" y qué es "proveedor tecnológico"

El art. 1.5.1.5.1.1 de la Res. 227/2025 da tres modos de operación. El numeral 2.1 es "un desarrollo informático propio o desarrollo informático adquirido". **O**

El [Oficio DIAN 15968 de 2025](https://normograma.dian.gov.co/dian/compilacion/docs/oficio_dian_15968_2025.htm), del 14 de noviembre de 2025 y publicado el 5 de octubre de 2026, define la diferencia (num. 3.1): **O**

- **Propio o adquirido:** el sistema es creado por el obligado a facturar o adquirido de terceros "para operar exclusivamente bajo su identificación bajo su propia cuenta y riesgo".
- **Proveedor tecnológico:** un tercero habilitado por la DIAN ejecuta con su software la generación, la transmisión y la entrega, bajo su NIT.

Otros puntos del oficio:

- Un software adquirido se puede usar "por adquisición de permisos de uso" (num. 3.2). La licencia open source de coral es ese permiso. **O** para la regla; **P** para aplicarla a coral.
- La DIAN asocia el ID del software al NIT de cada facturador (num. 3.2).
- La DIAN solo controla aspectos técnicos: XML, certificados, eventos y trazabilidad del código de software. No revisa licencias (num. 3.4 y 3.5).
- Toda solución debe superar las pruebas funcionales de habilitación (num. 3.6 y 3.7).

### Ruta A: proveedor tecnológico externo (estado actual)

- Matías actúa como PT. coral llama a Matías mediante el adaptador de `crates/infra`. El modo de operación de cada empresa es "PT" (num. 2.3), no "adquirido", porque Matías genera y transmite bajo su software.
- Cada empresa se habilita como facturador electrónico (art. 1.5.1.5.1.1), selecciona al PT, que debe estar habilitado (num. 4.1), y pasa el set de pruebas. **O**
- coral no necesita habilitación propia.

### Ruta A2: coral como desarrollo adquirido (sin PT)

- Cada empresa instala coral, que firma y transmite directo al web service de la DIAN, y lo registra como "desarrollo adquirido" con el NIT del fabricante, el nombre y el código del software (num. 3.1 del art. 1.5.1.5.1.1). **O**
- Cada empresa pasa su propio set de pruebas por web service. **O**
- Exige que coral implemente la firma XAdES, el CUFE y el web service de la DIAN, sin un intermediario.
- coral no necesita habilitación propia.

### Set de pruebas: tamaño

El tamaño no está en la Res. 227/2025: lo fija el portal de la DIAN para cada `TestSetId`. Las fuentes DIAN no coinciden:

| Fuente DIAN | PT o software propio | Solución gratuita |
|-------------|----------------------|-------------------|
| [Página "Ser facturador electrónico"](https://www.dian.gov.co/impuestos/factura-electronica/como-hacerlo/Paginas/ser-facturador-electronico.aspx) y [micrositio](https://micrositios.dian.gov.co/sistema-de-facturacion-electronica/proceso-de-registro-y-habilitacion-como-facturador-electronico) | 6 facturas, 2 notas débito, 2 notas crédito | 2 facturas, 1 nota débito, 1 nota crédito |
| [Presentación de habilitación (PDF anterior)](https://www.dian.gov.co/impuestos/factura-electronica/Documents/Presentacion_habilitacion.pdf) | 60 facturas, 20 notas crédito, 20 notas débito | 10 facturas, 2 y 2 |

Conclusión: la página vigente dice **6 + 2 + 2**. El 60/20/20 viene de un PDF anterior. El número real es el que muestra el portal de habilitación al asignar el set. **O**, con contradicción entre fuentes.

### La versión alojada multiempresa

- El oficio 15968/2025 no resuelve el caso de una sociedad que aloja el software para muchas empresas mientras otro PT genera y transmite. **P**
- Lo que sí dice: el modo "adquirido" opera bajo el NIT del facturador, por su cuenta y riesgo (num. 3.1), y el PT es quien genera y transmite por cuenta de terceros bajo su NIT.
- Si la versión alojada genera o transmite por cuenta de terceros, se parece a un PT. Si solo es la interfaz y Matías genera y transmite, el PT es Matías. **P**: confirmar con un abogado tributario o con una consulta formal a la DIAN.

### Ruta B: coral como proveedor tecnológico

Requisitos del **art. 1.5.1.8.1.1 de la Res. 227/2025** (antes art. 55 de la Res. 000165/2023), con base en el art. 616-4 del Estatuto Tributario y el art. 1.6.1.4.24 del Decreto 1625/2016. Todos **O**:

1. Ser sociedad constituida en Colombia o sucursal de sociedad extranjera.
2. Estar inscrito en el RUT.
3. Tener en el objeto social la generación, transmisión, expedición, entrega y recepción de la factura electrónica, de las notas y de los instrumentos derivados.
4. Tener un patrimonio contable de **20.000 UVT o más**, y de ese patrimonio, **10.000 UVT o más en propiedad, planta y equipo ubicados en Colombia**. Con la UVT 2026 son $1.047.480.000 COP de patrimonio y $523.740.000 COP en PPE.
5. Tener certificación **ISO 27001**, o un compromiso de entregarla en un máximo de 18 meses desde la notificación de la habilitación.
6. Tener un plan de contingencia para la continuidad del servicio, actualizado cada año.
7. Estar habilitado como facturador electrónico.
8. Documentar la infraestructura física, tecnológica y de seguridad, con la arquitectura del servicio. Se actualiza cada año.
9. Documentar los niveles de servicio: incidentes por criticidad y tiempos de respuesta.
10. Tener un canal de PQRSF con trazabilidad, que la DIAN pueda revisar.
11. Tener personal profesional en contabilidad, derecho y tecnología, con conocimiento de UBL, XML y XSD.
12. Autorizar la publicación de la razón social, el NIT y el correo en el registro de PT de la DIAN.
13. Entregar la información de representantes legales, junta directiva, socios y controlantes, con hojas de vida, y del personal técnico.

La habilitación como PT dura **5 años** y se puede renovar (art. 1.5.1.8.2.1). **O**

## Normas verificadas

| Norma | Qué hace | Tag |
|-------|----------|-----|
| Estatuto Tributario, arts. 616-1 y 616-4 | El sistema de facturación y los proveedores tecnológicos. | O |
| Decreto 1625 de 2016 | Decreto único reglamentario en materia tributaria. | O |
| [Res. 000165/2023](https://www.dian.gov.co/impuestos/factura-electronica/Documents/Anexo-Tecnico-Factura-Electronica-de-Venta-vr-1-9.pdf) | Origen del régimen actual. Hoy está compilada en la Res. 227/2025. | O |
| [Res. 000008/2024](https://normograma.dian.gov.co/dian/compilacion/docs/oficio_dian_1531_2024.htm) | Fija el 1 de mayo de 2024 para adoptar el anexo 1.9. Lo confirman el Concepto DIAN 1531/2024 y el art. 1.5.1.10.4 de la Res. 227/2025. | O |
| [Res. 000119/2024](https://normograma.dian.gov.co/dian/compilacion/docs/resolucion_dian_0119_2024.htm) | Del 30 de julio de 2024. Calendario del documento equivalente (fecha máxima: 1 de noviembre de 2024). **El XML es el que tiene valor legal**. La representación gráfica puede usar otro idioma y otra moneda (art. 5). | O |
| [Res. 000189/2024](https://normograma.dian.gov.co/dian/compilacion/docs/resolucion_dian_0189_2024.htm) | Del 30 de octubre de 2024. Reglas para operaciones de cambio de divisas y documento equivalente físico para pequeños prestadores de servicios públicos. No afecta a coral hoy. | O |
| [Res. 000202/2025](https://normograma.dian.gov.co/dian/compilacion/docs/resolucion_dian_0202_2025.htm) | Del 31 de marzo de 2025. Si el comprador pide la factura a su nombre, **solo** se le pueden pedir: nombre o razón social, tipo y número de identificación, y correo. Si no la pide a su nombre, no se piden datos. Cuando exista el servicio de consulta de la DIAN, solo se pide el número de identificación. Ese servicio no se puede usar de forma masiva (arts. 3 y 4). | O |
| [Res. 000227/2025](https://normograma.dian.gov.co/dian/compilacion/docs/resolucion_dian_0227_2025.htm) | Resolución Única. Su Título 5 regula la factura electrónica. | O |
| [Res. 000238/2025](https://normograma.dian.gov.co/dian/compilacion/docs/resolucion_dian_0238_2025.htm) | UVT 2026 = **$52.374** (art. 1.2.1 de la Res. 227/2025). | O |
| [Res. 000011/2026](https://normograma.dian.gov.co/dian/compilacion/docs/resolucion_dian_0011_2026.htm) | Del 23 de abril de 2026. Contingencia transitoria de regularización voluntaria (Decreto Legislativo 0240/2026): factura tipo 03 con `CustomizationID` = `20-REG`. Plazo máximo: 30 de abril de 2026. **Vencida.** | O |
| [Res. 000015/2021](https://normograma.dian.gov.co/dian/compilacion/docs/resolucion_dian_0015_2021.htm) | RADIAN: registro de la factura como título valor. | O |

### Anexo técnico

- El art. 1.5.1.10.2 de la Res. 227/2025 adopta la **versión 1.9** del anexo técnico de factura electrónica de venta y la versión 1.0 del documento equivalente. **O**
- Cada versión sigue vigente hasta que entre en vigencia la siguiente (art. 1.5.1.10.1). **O**
- En 2026, la única resolución en el normograma que modifica el Título 5 es la Res. 000011/2026. No hay una versión nueva del anexo adoptada. **O** (búsqueda en Croma del 2026-12-14)

### Doctrina 2025-2026 sobre facturación electrónica

| Documento | Regla | Tag |
|-----------|-------|-----|
| [Oficio 15968/2025](https://normograma.dian.gov.co/dian/compilacion/docs/oficio_dian_15968_2025.htm) | Desarrollo propio o adquirido frente a PT (ver la sección de rutas). | O |
| [Concepto 15975/2026](https://normograma.dian.gov.co/dian/compilacion/docs/oficio_dian_15975_2026.htm) | La factura se expide al hacer la venta, aunque no se haya pagado. La expedición incluye generar, transmitir, validar y entregar (art. 1.5.1.1.3.1). No hay un plazo general para facturar tarde. No expedir la factura es una infracción formal autónoma. | O |
| [Concepto 6698/2026](https://normograma.dian.gov.co/dian/compilacion/docs/oficio_dian_6698_2026.htm) | Un error material en un documento transmitido en debida forma no es "no transmitir en debida forma". La corrección se hace con nota crédito o con un documento nuevo (art. 1.5.1.5.6.1). El número de la factura anulada no se puede reutilizar. | O |
| [Oficio 19132/2026](https://normograma.dian.gov.co/dian/compilacion/docs/oficio_dian_19132_2026.htm) | Para eventos RADIAN se conservan el XML del evento (ApplicationResponse), la validación de la DIAN y el contenedor (AttachedDocument). El deber de conservar es del obligado, no del PT. Cambiar de PT no cambia ese deber. | O |

## Implicaciones para coral

| Requisito | Qué significa en el código |
|-----------|----------------------------|
| Anexo técnico 1.9 | Validar contra las reglas del anexo antes de enviar al proveedor. |
| Documento expedido solo si la DIAN lo valida | Ya cubierto: los documentos autorizados son inmutables y la emisión ambigua se consulta antes de reintentar (`AGENTS.md`). |
| Contingencia tipo 03 | La Res. 000011/2026 muestra que la DIAN usa `CustomizationID` para operaciones especiales. El modelo de factura debe aceptar ese campo sin cambiar el tipo. |
| ISO 27001, continuidad, SLA y PQRSF (solo ruta B) | Auditoría de accesos, cifrado de secretos, control de acceso por rol, plan de contingencia y gestión de incidentes. Parte ya existe en `docs/architecture.md`. |
| Ambientes separados | Habilitación y producción separados. Ya es una regla en `AGENTS.md`. |
| Factura al momento de la venta (Concepto 15975/2026) | No condicionar la emisión al pago. |
| Corrección por nota crédito (Concepto 6698/2026) | Bloquear la reutilización del número de una factura anulada. La nota crédito referencia la factura. |
| Datos del comprador (Res. 202/2025) | El formulario pide solo nombre o razón social, tipo y número de identificación, y correo. Ninguno es obligatorio si el comprador no pide la factura a su nombre. |
| Conservación (Oficio 19132/2026) | Guardar XML, validación DIAN y AttachedDocument de cada documento y evento, no solo el PDF. El deber sigue siendo de la empresa aunque Matías también guarde copia. |
| XML con valor legal (Res. 119/2024) | El XML validado es el documento. El PDF es solo la representación gráfica. |

## Herramientas para verificar

- Croma `CUSTOM_CROMA_DIAN_DOCTRINA_SEARCH` y `CUSTOM_CROMA_DIAN_DOCTRINA_DOCUMENT`: buscan y leen normas y doctrina en el normograma DIAN.
- Croma `CUSTOM_CROMA_DIAN_ELECTRONIC_DOCUMENT`: valida un documento por CUFE y NIT contra el registro de la DIAN.
- [Catálogo VPFE DIAN](https://catalogo-vpfe.dian.gov.co/User/SearchDocument): consulta pública por CUFE.

## Pendientes

1. Confirmar con un abogado tributario, o con una consulta formal a la DIAN, si la versión alojada multiempresa exige habilitación como PT. La doctrina no lo resuelve.
2. Decidir entre la ruta A, la A2 y la B.
3. Comprobar en el portal de habilitación el tamaño real del set de pruebas (6+2+2 o 60+20+20).
