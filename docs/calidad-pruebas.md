# Cómo medir la calidad de las pruebas del backend

Esta guía permite repetir las mediciones de cobertura, mutación y complejidad del backend de coral.

## Preparación

Instalar las herramientas una sola vez. Las versiones fijadas funcionan con Rust 1.85.1:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
rustup component add clippy llvm-tools-preview
cargo install --locked cargo-mutants@26.0.0 cargo-llvm-cov@0.6.21
```

Las pruebas con PostgreSQL necesitan una base de pruebas, nunca la base de la aplicación. Si otra rama aplicó una migración que todavía no está en `main`, las pruebas fallan con `VersionMissing`; en ese caso usar una base de pruebas propia, por ejemplo `coral_calidad_test`. Las pruebas cambian la clave del rol `coral_app`, así que dos mediciones simultáneas contra la misma base se pisan. Usar una base propia:

```bash
export CORAL_REQUIRE_DB_TESTS=1
export CORAL_TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/coral_test
export RUST_TEST_THREADS=1
unset MATIAS_SANDBOX_API_KEY
```

Todas las órdenes siguientes se ejecutan desde `backend/`.

## Cobertura

```bash
cargo llvm-cov --workspace --summary-only -- --test-threads=1
cargo llvm-cov --workspace --json --output-path /tmp/coral-cov.json -- --test-threads=1
```

El resumen muestra líneas, regiones y funciones por archivo. La cobertura de ramas no está disponible en Rust estable, por eso se usa la de regiones como aproximación.

## Mutación

`cargo-mutants` cambia el código a propósito, por ejemplo un `>` por `>=`, y corre las pruebas. Si alguna prueba falla, el mutante queda atrapado (`caught`). Si todas pasan, queda sin detectar (`missed`) y esa lógica no está realmente probada.

Módulos críticos:

```bash
cargo mutants -p coral-domain -f 'crates/domain/src/facturas/*.rs' --jobs 4 --timeout-multiplier 3 --output /tmp/mutantes-dominio
cargo mutants -f crates/infra/src/secretos.rs -f crates/api/src/auth.rs -f crates/infra/src/db.rs --jobs 1 --timeout-multiplier 3 --output /tmp/mutantes-secretos
cargo mutants -p coral-infra -f crates/infra/src/facturacion/matias/casa_software.rs -f crates/infra/src/facturacion/matias/credenciales_plataforma.rs --jobs 4 --timeout-multiplier 3 --output /tmp/mutantes-casa-infra
cargo mutants -p coral-api -f crates/api/src/administracion/aprovisionamiento.rs --jobs 1 --timeout-multiplier 3 --output /tmp/mutantes-casa-api
cargo mutants -f crates/app/src/facturas/emision.rs -f crates/app/src/resultado_emision.rs -f 'crates/app/src/notas/*.rs' -f crates/app/src/maquina_estados.rs -f crates/api/src/facturas/emision.rs --jobs 1 --timeout-multiplier 3 --output /tmp/mutantes-emision
```

Todo el backend, que tarda varias horas:

```bash
cargo mutants --workspace --jobs 2 --timeout-multiplier 3 --output /tmp/mutantes-todo
```

Resultados en `<salida>/mutants.out/`: `caught.txt`, `missed.txt`, `timeout.txt` y `unviable.txt`. El puntaje de mutación es `caught / (caught + missed + timeout)`. Los mutantes `unviable` no compilan y no cuentan.

Usar `--jobs 1` cuando las pruebas tocan PostgreSQL en el puerto 55432, porque varias copias en paralelo comparten la base y el rol `coral_app`.

## Complejidad

```bash
echo 'cognitive-complexity-threshold = 8' > clippy.toml
cargo clippy --lib --bins -- -W clippy::cognitive_complexity
rm clippy.toml
```

## Compuertas antes de subir cambios

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
```
