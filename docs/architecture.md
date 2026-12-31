# Arquitectura de coral

## Una empresa por instalación, código para muchas

coral se instala para una sola empresa emisora. Una versión alojada aparte, en otro repositorio, atiende a muchas empresas: reutiliza los crates de coral (`domain`, `infra`, `app`) como dependencia y añade la capa multiempresa sin copiar código.

- Todas las entidades llevan `empresa_id` desde el inicio.
- coral limita la instalación a una empresa. La limitación es una regla, no una ausencia del modelo.

## Datos dinámicos

Ningún dato de empresa se escribe en el código. Todo vive en la base de datos:

- NIT y DV, razón social, régimen y responsabilidades.
- Resolución de facturación: prefijo, rangos y vigencia.
- Certificado .p12 y su clave.
- Credenciales del proveedor de facturación.
- Ambiente: habilitación o producción.
- Logo y datos de contacto para la representación gráfica.

Los datos se cargan con una configuración inicial. El archivo declarativo `empresa.example.toml` documenta cada campo y nunca lleva valores reales.

## Usuarios

Varios usuarios por empresa, con roles.

## Secretos

El certificado, su clave y las credenciales del proveedor se guardan cifrados en la base de datos. La llave de cifrado viene del entorno y nunca se guarda en la base.

La excepción es el token de Casa de Software de Matías: es un secreto de la instalación, no de una empresa, y vive solo en las variables de entorno del servidor, una por ambiente. No se copia a la base, al repositorio ni a la imagen. Ver [modelos de conexión](modelos-conexion-matias.md).

## Proveedor de facturación

El proveedor va detrás de un adaptador en `crates/infra`. Matías es el primero, no el único.

## Base de datos

PostgreSQL estándar. Desarrollo y la versión alojada usan Neon por sus ramas, pero el código no depende de nada exclusivo de Neon: quien instale coral puede usar cualquier PostgreSQL.

## Roles

- Cada empresa tiene su propio administrador, que gestiona sus usuarios y roles.
- Aparte existe un rol de plataforma (súper admin), separado de las membresías de empresa. Se modela en coral desde el inicio aunque su uso principal sea la versión alojada.

## Panel de plataforma

Panel del súper admin, construido dentro del producto y servido por el backend:

- Vista macro: todas las empresas, su estado, facturas emitidas, errores con el proveedor y certificados por vencer.
- Vista atómica: una empresa en detalle, con sus usuarios, facturas y configuración.
- Es de solo lectura por defecto.
- Cada acceso del súper admin a los datos de una empresa queda registrado: quién, cuándo y qué consultó.
- No se usan herramientas externas con acceso directo a la base para esto, porque se saltan las reglas del dominio.
