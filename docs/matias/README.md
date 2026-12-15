# Documentación Matías para integración coral — índice

> **Aviso.** Estas son notas propias del proyecto coral sobre la API de Matías: un resumen, contradicciones entre fuentes y resultados de pruebas en sandbox. No son documentación oficial y no están afiliadas a Matías (LOPEZSOFT). La fuente de verdad es la documentación oficial en [docs.matias-api.com](https://docs.matias-api.com) ([índice para agentes](https://docs.matias-api.com/llms.txt), [OpenAPI](https://docs.matias-api.com/openapi.json)). Cada tabla de siglas enlaza la página oficial de donde sale cada dato. Si algo de aquí contradice la documentación oficial, gana la oficial: abre un issue.

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (versión de referencia; ver [facturas/contradicciones.md](facturas/contradicciones.md)) · Tags y siglas: este README

Guía de lectura para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Cada carpeta documenta un **área** con README, endpoints, payload, errores y contradicciones. Este nivel enlaza el **flujo end-to-end** sin duplicar el detalle por dominio.

## Propósito

- Ordenar las piezas necesarias para emitir factura electrónica de venta (FEV), consultar estado, descargar adjuntos y emitir notas crédito/débito con reintentos seguros.
- Registrar qué está **comprobado**, **inferido** o **en contradicción** entre fuentes oficiales, OpenAPI y evidencia de sandbox/producción.
- Mantener fronteras de coral: sin secretos en el repo, ids de ejemplo sintéticos y decisiones alineadas con `AGENTS.md` del monorepo coral.

## Tags y siglas de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Oficial (documentación Matías) |
| **I** | Inferido (origen indicado en celda o nota) |
| **S** | Verificado en sandbox o producción por pruebas previas; detalle en `contradicciones.md` del área |
| **N** | No documentado en fuentes consultadas |
| **C** | Contradicción entre fuentes; id en `contradicciones.md` del área |

| Sigla | Fuente oficial de Matías |
|-------|----------------------------------------------------------|
| OA | [openapi.json](https://docs.matias-api.com/openapi.json) |
| BF | [docs/billing-fields.md](https://docs.matias-api.com/docs/billing-fields.md) |
| QK | [docs/sandbox/quickstart.md](https://docs.matias-api.com/docs/sandbox/quickstart.md) |
| IA | [docs/endpoints/intro-auth.md](https://docs.matias-api.com/docs/endpoints/intro-auth.md) |
| AG | [ai/AGENTS.md](https://docs.matias-api.com/ai/AGENTS.md) |
| SK | [ai/matias-api-skill/SKILL.md](https://docs.matias-api.com/ai/matias-api-skill/SKILL.md) |
| QS | [docs/endpoints/queries-status.md](https://docs.matias-api.com/docs/endpoints/queries-status.md) |
| AI | [docs/endpoints/autoincrement.md](https://docs.matias-api.com/docs/endpoints/autoincrement.md) |
| DR | [docs/endpoints/dian-resolutions.md](https://docs.matias-api.com/docs/endpoints/dian-resolutions.md) |
| RJ | [docs/response-json.md](https://docs.matias-api.com/docs/response-json.md) |
| MV | [docs/sandbox/magic-values.md](https://docs.matias-api.com/docs/sandbox/magic-values.md) |

Las áreas repiten la tabla de siglas ampliada en su README. Referencias cruzadas entre áreas usan el prefijo de carpeta y el id en `contradicciones.md` (ej. entrada **CN7** en [notas/contradicciones.md](notas/contradicciones.md)).

## Áreas documentadas

| Carpeta | Qué cubre | Ids de contradicción / evidencia | Estado |
|---------|-----------|-----------------------------------|--------|
| [autenticacion/](autenticacion/README.md) | Registro, login, PAT, perfil, `client_uuid` | [contradicciones.md](autenticacion/contradicciones.md) (CA*, SA*) | Completo |
| [empresa-configuracion/](empresa-configuracion/README.md) | Empresa, Casa de Software, resoluciones, software DIAN, certificado, monedas, habilitación | [contradicciones.md](empresa-configuracion/contradicciones.md) (CG*, SG*) | Completo |
| [catalogos/](catalogos/README.md) | Catálogos públicos DIAN, utilidades DV y números a letras | [contradicciones.md](catalogos/contradicciones.md) (CT*, ST*) | Completo |
| [facturas/](facturas/README.md) | FEV (`type_document_id` 7), emisión manual/autoincremento, interpretación de respuesta | [contradicciones.md](facturas/contradicciones.md) | Completo |
| [consultas-numeracion/](consultas-numeracion/README.md) | Listado, estado, PDF/XML, autoincremento, polling `98`, regla 90 | [contradicciones.md](consultas-numeracion/contradicciones.md) (CQ*, SQ*) | Completo |
| [notas/](notas/README.md) | NC/ND FEV y POS (5/4/94/93), referencias y autoincremento | [contradicciones.md](notas/contradicciones.md) (CN*, SN*) | Completo |
| [sandbox/](sandbox/README.md) | Cuenta sandbox, magic values, Test Cert, quickstart, límites | [contradicciones.md](sandbox/contradicciones.md) (CB*, SB*) | Completo |
| [administracion/](administracion/README.md) | Plantillas PDF, reportes, marca de correo, membresías, `402` | [contradicciones.md](administracion/contradicciones.md) (CI*, SI*) | Completo |
| [documento-soporte/](documento-soporte/README.md) | DS (`11`) y nota de ajuste (`15`) | [contradicciones.md](documento-soporte/contradicciones.md) (CD*, SD*) | Completo |
| [pos/](pos/README.md) | POS electrónico dedicado (documento equivalente, notas POS 94/93, autoincremento POS) | [contradicciones.md](pos/contradicciones.md) (CP*, SP*) | Completo |
| [webhooks/](webhooks/README.md) | Webhooks salientes: registro, eventos, firma, reintentos y entrega | [contradicciones.md](webhooks/contradicciones.md) (CWH*, SWH*) | Completo |
| [radian/](radian/README.md) | RADIAN: eventos de aceptación, reclamo y endoso, consulta de eventos | [contradicciones.md](radian/contradicciones.md) (CR*, SR*) | Completo |
| [bulk/](bulk/README.md) | Emisión masiva asíncrona (bulk) y consulta de lotes | [contradicciones.md](bulk/contradicciones.md) (CBK*, SBK*) | Completo |
| [maticerts/](maticerts/README.md) | Maticerts: certificados digitales y firma | [contradicciones.md](maticerts/contradicciones.md) (CZ*, SZ*) | Completo |
| [nomina/](nomina/README.md) | Nómina electrónica (/ep/*) y notas de ajuste | [contradicciones.md](nomina/contradicciones.md) (CNO*, SNO*) | Completo |
| [sector-salud/](sector-salud/README.md) | Sector salud (/health/*) | [contradicciones.md](sector-salud/contradicciones.md) (CH*, SH*) | Completo |

## Orden de lectura recomendado (construir emisión)

1. [flujo-emision.md](flujo-emision.md) — mapa operativo paso a paso.
2. [sandbox/README.md](sandbox/README.md) — si el ambiente inicial es sandbox.
3. [autenticacion/README.md](autenticacion/README.md) — cuenta, verificación de correo y PAT.
4. [empresa-configuracion/README.md](empresa-configuracion/README.md) — checklist resolución, software, certificado.
5. [catalogos/README.md](catalogos/README.md) — qué ids resolver en runtime (`taxes`, `identity-documents`, `currencies`, …).
6. [facturas/README.md](facturas/README.md) + [payload.md](facturas/payload.md) — FEV.
7. [consultas-numeracion/README.md](consultas-numeracion/README.md) — post-emisión, incertidumbre y autoincremento.
8. [notas/README.md](notas/README.md) — NC/ND tras FEV autorizada.
9. [administracion/README.md](administracion/README.md) — PDF con plantilla, cupo y correo (opcional en MVP).

## Reglas del repo (coral)

- Documentación pública: **nunca** tokens, PAT, contraseñas, certificados `.p12` ni datos de clientes reales. Ejemplos: correo `usuario@example.com`, NIT sintético `900000001`, CUFE placeholder `CUFE_EJEMPLO`, `Bearer TOKEN`.
- Ante emisión ambigua (**409**, **503**, **500** `DOCUMENT_POSSIBLY_SENT`, timeout): **consultar** (`GET /documents/{uuid}`, `GET /status`) antes de reintentar; no avanzar consecutivo a ciegas (ver [facturas/contradicciones.md](facturas/contradicciones.md), reintento seguro).
- FEV estándar: `type_document_id` **7** (ver [facturas/contradicciones.md](facturas/contradicciones.md), tipo de documento); no usar id `1` de ejemplos antiguos.
- Base URL sandbox: `https://sandbox-api.matias-api.com/api/ubl2.1` (ver [autenticacion/contradicciones.md](autenticacion/contradicciones.md), URL sandbox); producción solo con URL contractual (ver [facturas/contradicciones.md](facturas/contradicciones.md), URL producción).
- No modificar `AGENTS.md` ni `docs/architecture.md` desde esta documentación; esta carpeta es referencia de integración externa.

## Índice de archivos en esta carpeta

| Archivo | Contenido |
|---------|-----------|
| [flujo-emision.md](flujo-emision.md) | Flujo numerado token → FEV autorizada → NC/ND; reglas top 10; preguntas abiertas |