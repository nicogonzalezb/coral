# Cómo contribuir a coral

Gracias por ayudar. coral emite facturas ante la DIAN: un error puede costar dinero a una empresa real. Por eso pedimos cambios pequeños, con pruebas y fáciles de revisar.

## Antes de empezar

1. Lee el [README](README.md) y [docs/architecture.md](docs/architecture.md).
2. Lee [AGENTS.md](AGENTS.md). Tiene las reglas de código, dominio y seguridad. Aplican a personas y a agentes de IA.
3. Busca un issue abierto. Los issues con la etiqueta `good first issue` son buenos para empezar.
4. Si quieres hacer algo que no tiene issue, abre uno primero y explica la idea. Así no pierdes tiempo en algo que no va a entrar.
5. Comenta en el issue que lo vas a tomar.

## Preparar tu entorno

```bash
scripts/instalar.sh --modo local --admin-email tu@correo.com
scripts/arrancar.sh
```

El modo local no necesita cuentas externas. Solo necesitas una cuenta de Matías si vas a probar la emisión contra el sandbox. Más opciones en el [README](README.md#instalar).

## Flujo de trabajo

1. Haz un fork del repo y crea una rama desde `main`:

   ```bash
   git switch -c feat/notas-credito
   ```

   Prefijos de rama: `feat/`, `fix/`, `docs/`, `refactor/`, `test/`, `chore/`.

2. Haz el cambio. Un pull request resuelve una sola cosa.
3. Corre las verificaciones antes de abrir el pull request:

   ```bash
   cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
   cd frontend && npm run build && npm test
   ```

   Si tu cambio toca PostgreSQL o RLS, corre también `scripts/test-neon.sh`. Sin base de datos, esas pruebas se omiten y no verifican nada.

4. Abre el pull request contra `main` y llena la plantilla.
5. Si es tu primer pull request, firma el [CLA](CLA.md) desde el comentario del bot.
6. El CI tiene que pasar. Un mantenedor revisa el cambio y puede pedir ajustes.

## Mensajes de commit

Usamos [Conventional Commits](https://www.conventionalcommits.org/es/) en español:

```
feat(backend): emitir notas crédito
fix(frontend): mostrar el error de validación de Matías
docs: explicar la conciliación de emisiones
```

## Reglas que no se negocian

Están completas en [AGENTS.md](AGENTS.md). Las más importantes:

- **Nunca subas secretos.** Ni `.env`, ni tokens, ni certificados, ni datos de clientes reales. Usa valores ficticios, por ejemplo el NIT `900000001`.
- **Dinero con `rust_decimal`.** Nunca `f32` ni `f64`.
- **Un documento autorizado no se modifica.** Se corrige con un documento nuevo, por ejemplo una nota crédito.
- **Cada consulta filtra por empresa.** No debe haber forma de leer datos de otra empresa.
- **Ante una emisión incierta, consulta antes de reintentar.** Nunca reintentes a ciegas.
- **No debilites pruebas, RLS ni el CI** para que algo pase.
- **Proveedores externos solo por el adaptador** en `backend/crates/infra`.
- **Código sin comentarios.** Si algo necesita un comentario, reescríbelo hasta que se entienda solo.

Los cambios que tocan aislamiento entre empresas, autorización, dinero, emisión, reintentos o migraciones fiscales reciben una revisión más estricta. Explica en el pull request cómo los probaste.

## Documentación del proveedor

[docs/matias/](docs/matias/) son notas propias de coral sobre la API de Matías. No son documentación oficial. Si encuentras una diferencia con [docs.matias-api.com](https://docs.matias-api.com), la oficial gana: abre un issue con el enlace.

## Usar agentes de IA

Puedes usar Claude Code, Cursor, Codex u otro agente. El agente lee [AGENTS.md](AGENTS.md) y sigue las mismas reglas. Tú eres responsable del código que envías: revisa el diff completo antes de abrir el pull request.

## Reportar una vulnerabilidad

No abras un issue público. Sigue [SECURITY.md](SECURITY.md).

## Licencia

coral usa la licencia [AGPL-3.0](LICENSE).

Antes de aceptar tu primer pull request te pedimos firmar el [acuerdo de licencia de contribución (CLA)](CLA.md). Un bot de [CLA Assistant](https://cla-assistant.io) deja un comentario en el pull request con el enlace. Lo firmas una sola vez con tu cuenta de GitHub.

Por qué lo pedimos: conservas la autoría de tu código, pero das permiso al mantenedor para usarlo también en la versión alojada de coral. Sin el CLA, esa versión no podría incluir tu contribución.
