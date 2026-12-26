---
name: instalar-coral
description: Instala, configura y arranca coral de punta a punta (base de datos, Neon Auth, migraciones, claves, .env, admin inicial). Usar cuando la persona pide instalar, montar, configurar, levantar, arrancar o probar coral, o correr las pruebas de base de datos en una rama de Neon. Triggers: instalar coral, instálamelo, montar coral, levantar coral, arrancar coral, configurar Neon, Neon Auth, test con Neon.
---

# Instalar coral

El objetivo es que la persona escriba un solo prompt y termine con coral funcionando. Haz tú todo lo que se pueda automatizar. Detente solo para lo que exige a la persona: iniciar sesión en un servicio, aprobar algo con costo, o un dato que solo ella conoce.

## 1. Pregunta una sola vez

Con una sola pregunta (AskUserQuestion), pide:

- **Modo:**
  - `local`: PostgreSQL local (contenedor Docker `postgres:17` en el puerto `54322`, o una URL propia con `--database-url`) y autenticación con Neon Auth.
  - `nube`: PostgreSQL en Neon y autenticación con Neon Auth. Recomendado para usarlo en serio o con un equipo; Neon además da ramas para probar sin tocar los datos.
- **URL de Neon Auth (`--neon-auth-url`):** el endpoint de Neon Auth del proyecto (ej. `https://ep-xxx.neonauth.us-east-1.aws.neon.tech/neondb/auth`).
- **Administrador inicial:** el UUID del usuario en Neon Auth (`--admin-id`), o su correo (`--admin-email`, válido cuando la base de datos contiene la tabla `neon_auth."user"`).

## 2. Instala lo que falte

Revisa con `command -v` qué herramientas hay. El script también falla con el comando exacto si falta alguna. En macOS instala lo que falte sin preguntar de nuevo, porque la persona ya pidió la instalación:

| Falta | Comando |
|---|---|
| Rust | `curl https://sh.rustup.rs -sSf \| sh -s -- -y` |
| Node.js 20+ | `brew install node` |
| psql | `brew install libpq && brew link --force libpq` |
| sqlx-cli | `cargo install sqlx-cli --no-default-features --features rustls,postgres` (tarda unos 5 minutos: córrelo en segundo plano) |
| Docker (solo local sin `--database-url`) | `brew install colima docker && colima start` |
| neonctl (solo nube) | `brew install neonctl` |

Si la persona usa Linux, usa el gestor de paquetes de su distribución.

## 3. Neon y Neon Auth

- **Sesión de Neon (modo nube):** `neonctl auth` abre el navegador y falla sin una terminal interactiva. Si `neonctl me` falla, abre una pestaña de terminal para la persona con `neonctl auth` (o pídele que lo corra) y espera a que termine.
- **Proyecto de Neon (modo nube):** el script busca un proyecto llamado `coral` (o el nombre de `--neon-nombre`, por ejemplo `coral-dev`) y lo crea si no existe. También puedes pasar el ID con `--neon-proyecto`. Si la cuenta tiene varias organizaciones, el script se detiene y las lista: pregunta a la persona cuál usar y pásala con `--neon-org`.
- **Neon Auth:** pide a la persona que habilite Neon Auth en su proyecto de Neon, copie la Auth URL y cree el usuario administrador en la consola de Neon (Neon Auth); luego definirá su contraseña usando «¿Olvidaste tu contraseña?» en la pantalla de inicio de sesión.
  - Si se usa `--admin-email` en modo nube, el instalador busca el UUID en `neon_auth."user"`.
  - Si el usuario todavía no existe en esa tabla (o en modo local), pide a la persona su UUID (desde el panel de Neon Auth o ejecutando `SELECT id, email FROM neon_auth."user";` en la base Neon) y pásalo con `--admin-id`.
- **Dominios de confianza (*trusted domains*):** asegúrate de agregar el origen de la app (por ejemplo `http://127.0.0.1:5173` y `http://localhost:5173` en local, o el dominio público en despliegue) en los dominios de confianza (*trusted domains*) de Neon Auth para que el inicio de sesión y los enlaces de restablecimiento de contraseña funcionen.
- **Claves de firma:** coral acepta JWT EdDSA (`OKP`), ES256 (`EC`) y RS256 (`RSA`). El instalador verifica automáticamente `/.well-known/jwks.json` de Neon Auth.

## 4. Corre el instalador

```bash
scripts/instalar.sh --modo local --neon-auth-url URL --admin-id UUID [--database-url URL_PG]
scripts/instalar.sh --modo nube --neon-auth-url URL --admin-email CORREO [--neon-org ID] [--neon-nombre NOMBRE] [--neon-proyecto ID]
```

El script se puede repetir sin daño. Reutiliza `CORAL_SECRETS_KEY` y la clave de `coral_app` que ya están en `backend/.env`. Si falla, lee el mensaje de error, corrige la causa y vuelve a correrlo.

## 5. Arranca y comprueba

1. Corre `scripts/arrancar.sh` en segundo plano.
2. Espera a que `curl -fsS http://127.0.0.1:8000/health` responda.
3. Abre `http://127.0.0.1:5173` en el navegador.

## 6. Entrega

Dile a la persona, en este orden:

1. Inicia sesión en `http://127.0.0.1:5173` con tu cuenta de Neon Auth y crea la empresa.
2. Para emitir faltan el token de Matías y la resolución de la DIAN: se cargan en la interfaz.
3. Guarda una copia segura de `CORAL_SECRETS_KEY` (está en `backend/.env`): sin ella no se descifran los secretos guardados.

## Pruebas de base de datos

Las pruebas de PostgreSQL cambian la contraseña de `coral_app`. **Nunca** las corras contra la base que usa la aplicación. Usa una rama temporal de Neon, que el script crea y borra:

```bash
scripts/test-neon.sh
```

## Reglas

- No muestres, copies ni leas en voz alta el contenido de `backend/.env` ni `frontend/.env.local`.
- Nunca hagas commit de esos archivos: git ya los ignora.
- No crees cuentas a nombre de la persona. Ella inicia sesión; tú haces el resto.
- Si el script dice que `backend/.env` existe sin una `CORAL_SECRETS_KEY` válida, **no** lo borres ni generes otra clave: pregunta a la persona. Perder esa clave deja ilegibles los secretos guardados.
