---
name: instalar-coral
description: Instala, configura y arranca coral de punta a punta (base de datos, Auth, migraciones, claves, .env, admin inicial). Usar cuando la persona pide instalar, montar, configurar, levantar, arrancar o probar coral, o correr las pruebas de base de datos en una rama de Neon. Triggers: instalar coral, instálamelo, montar coral, levantar coral, arrancar coral, configurar Neon, Supabase local, test con Neon.
---

# Instalar coral

El objetivo es que la persona escriba un solo prompt y termine con coral funcionando. Haz tú todo lo que se pueda automatizar. Detente solo para lo que exige a la persona: iniciar sesión en un servicio, aprobar algo con costo, o un dato que solo ella conoce.

## 1. Pregunta una sola vez

Con una sola pregunta (AskUserQuestion), pide:

- **Modo:**
  - `local` (recomendado para probar): PostgreSQL y Auth de Supabase en Docker. No necesita cuentas.
  - `nube`: PostgreSQL en Neon y Auth en un proyecto de Supabase. Para usarlo en serio o con un equipo. Neon da ramas para probar sin tocar los datos.
- **Correo del administrador inicial.** A ese correo llega la invitación.

## 2. Instala lo que falte

Revisa con `command -v` qué herramientas hay. El script también falla con el comando exacto si falta alguna. En macOS instala lo que falte sin preguntar de nuevo, porque la persona ya pidió la instalación:

| Falta | Comando |
|---|---|
| Rust | `curl https://sh.rustup.rs -sSf \| sh -s -- -y` |
| Node.js 20+ | `brew install node` |
| psql | `brew install libpq && brew link --force libpq` |
| sqlx-cli | `cargo install sqlx-cli --no-default-features --features rustls,postgres` (tarda unos 5 minutos: córrelo en segundo plano) |
| Supabase CLI | `brew install supabase/tap/supabase` |
| Docker (solo local) | `brew install colima docker && colima start` |
| neonctl (solo nube) | `brew install neonctl` |

Si la persona usa Linux, usa el gestor de paquetes de su distribución.

## 3. Solo en modo nube: sesiones y proyecto

`neonctl auth` y `supabase login` abren el navegador y fallan sin una terminal interactiva. Si `neonctl me` o `supabase projects list` fallan, abre una pestaña de terminal para la persona con ese comando (o pídele que lo corra) y espera a que termine.

- **Neon:** el script busca un proyecto llamado `coral` (o el nombre de `--neon-nombre`, por ejemplo `coral-dev`) y lo crea si no existe. También puedes pasar el ID con `--neon-proyecto`. Si la cuenta tiene varias organizaciones, el script se detiene y las lista: pregunta a la persona cuál usar y pásala con `--neon-org`.
- **Supabase:** busca el proyecto con `supabase projects list`. Si no existe, pregunta antes de crearlo, porque el plan gratuito tiene un límite de proyectos. Pide a la persona que lo cree en su terminal con `supabase projects create coral --org-id ORG --region REGION`: la CLI le pide la contraseña de la base, que así no pasa por el chat ni por la línea de comandos. coral no usa esa base, pero Supabase la exige.
- **URLs de Auth:** el enlace de invitación solo funciona si Supabase permite `http://127.0.0.1:5173`. Pide a la persona que lo configure en el panel: Authentication > URL Configuration, con Site URL `http://127.0.0.1:5173` y la misma URL en Redirect URLs. Después corre el script con `--urls-ya-configuradas`.
  - **Nunca** pidas un token personal de Supabase en el chat: da acceso a toda la cuenta. Si la persona prefiere usar `SUPABASE_ACCESS_TOKEN`, que exporte el token y corra el script ella misma en su terminal.
- **Claves de firma:** coral solo acepta JWT ES256 o RS256. Si el script dice que el JWKS no tiene claves asimétricas, guía a la persona por Project Settings > JWT Keys para migrar y rotar a la clave ECC (P-256).

## 4. Corre el instalador

```bash
scripts/instalar.sh --modo local --admin-email CORREO
scripts/instalar.sh --modo nube --admin-email CORREO --supabase-ref REF [--neon-org ID] [--neon-nombre NOMBRE] [--neon-proyecto ID] [--urls-ya-configuradas]
```

El script se puede repetir sin daño. Reutiliza `CORAL_SECRETS_KEY` y la clave de `coral_app` que ya están en `backend/.env`. Si falla, lee el mensaje de error, corrige la causa y vuelve a correrlo.

## 5. Arranca y comprueba

1. Corre `scripts/arrancar.sh` en segundo plano.
2. Espera a que `curl -fsS http://127.0.0.1:8000/health` responda.
3. Abre `http://127.0.0.1:5173` en el navegador.

## 6. Entrega

Dile a la persona, en este orden:

1. Abre el correo de invitación: en modo local llega a Mailpit (`http://127.0.0.1:54324`); en nube, a su correo.
2. Define la contraseña desde el enlace y crea la empresa.
3. Para emitir faltan el token de Matías y la resolución de la DIAN: se cargan en la interfaz.
4. Guarda una copia segura de `CORAL_SECRETS_KEY` (está en `backend/.env`): sin ella no se descifran los secretos guardados.

## Pruebas de base de datos

Las pruebas de PostgreSQL cambian la contraseña de `coral_app`. **Nunca** las corras contra la base que usa la aplicación. Usa una rama temporal de Neon, que el script crea y borra:

```bash
scripts/test-neon.sh
```

## Reglas

- No muestres, copies ni leas en voz alta el contenido de `backend/.env`, `frontend/.env.local` ni `supabase/signing_keys.json`.
- Nunca hagas commit de esos archivos: git ya los ignora.
- No crees cuentas a nombre de la persona. Ella inicia sesión; tú haces el resto.
- No corras `supabase start` directamente en un clon nuevo: falla hasta que `scripts/instalar.sh` crea `supabase/signing_keys.json`. Usa `scripts/arrancar.sh`.
- Si el script dice que `backend/.env` existe sin una `CORAL_SECRETS_KEY` válida, **no** lo borres ni generes otra clave: pregunta a la persona. Perder esa clave deja ilegibles los secretos guardados.
