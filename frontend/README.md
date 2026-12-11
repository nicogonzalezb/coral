# Coral frontend

Aplicación React, TypeScript y Vite para la interfaz de facturación de Coral. Incluye el logo en `public/coral-logo.svg`. Se conecta al backend Rust de Coral (`../backend`).

## Estructura

- `public/` — recursos estáticos (incluido `coral-logo.svg`).
- `src/` — código fuente de la aplicación.
- `tests/` — pruebas Playwright con HTTP simulado.

## Requisitos y variables de entorno

- Node.js 20 o posterior y npm.
- Un proyecto Supabase con URL y clave publicable/anon.
- Copia `.env.example` a `.env.local` para desarrollo local (o `.env.production.example` a `.env.production.local` para modo producción con `npm run dev:production`).
- Los archivos `.env*` de ejemplo solo usan valores ficticios. Nunca subas archivos `.env` ni claves privadas, `service_role`, tokens o credenciales de servidor.

## Estado actual del backend Coral

El backend Rust de Coral implementa actualmente solo `GET /health` y `GET /me`. Los endpoints de facturas (`/companies/{company_id}/invoices` y rutas derivadas) aún no están implementados, por lo que el servidor responde `can_issue=false` y la interfaz muestra la emisión como bloqueada hasta que se completen en el backend.

## Comandos

- `npm install` — instala dependencias.
- `npm run dev` — inicia el servidor de desarrollo en `http://127.0.0.1:5173`.
- `npm run build` — comprueba TypeScript (`tsc -b`) y genera `dist/` (`vite build`).
- `npm test` — ejecuta las pruebas Playwright (`playwright test`) contra HTTP simulado (en la primera ejecución puede requerir `npx playwright install chromium`).

## Contrato HTTP

Todas las llamadas autenticadas al backend Coral envían `Authorization: Bearer <access_token>`:

- `GET /me`: `{user_id, email, companies: [{id, nit, dv, legal_name, environment, role, can_issue, issue_block_reason, can_view_provider_history}]}`.
- `/companies/{company_id}/invoices`: listado, creación/edición de borradores, cálculo (`/calculate`), emisión con `Idempotency-Key` (`/issue`), conciliación (`/reconcile`), descarga de documentos (`/documents/{pdf|xml}`) e histórico remoto (`/provider-history`).
