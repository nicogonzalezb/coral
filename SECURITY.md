# Seguridad

coral maneja datos fiscales y secretos de empresas. Tomamos en serio cualquier reporte.

## Cómo reportar una vulnerabilidad

**No abras un issue público.**

1. Ve a la pestaña [Security](https://github.com/nicogonzalezb/coral/security) del repo.
2. Haz clic en **Report a vulnerability**.
3. Describe el problema, cómo reproducirlo y qué impacto tiene.

Respondemos en un plazo de 7 días.

## Qué cuenta como vulnerabilidad

- Leer o cambiar datos de otra empresa (fallo de aislamiento o de RLS).
- Saltarse la autenticación o los roles.
- Secretos, tokens o claves expuestos en logs, errores o respuestas.
- Emitir, modificar o duplicar un documento sin autorización.

## Versiones con soporte

Solo la rama `main` recibe correcciones de seguridad.
