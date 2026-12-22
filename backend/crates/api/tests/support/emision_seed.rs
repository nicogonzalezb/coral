use chrono::NaiveDate;
use coral_domain::TipoSecreto;
use sqlx::PgPool;
use uuid::Uuid;

pub async fn sembrar_resolucion_y_token(admin: &PgPool, empresa_id: Uuid) {
    sqlx::query(
        "UPDATE empresas SET resolucion_numero = $2, resolucion_prefijo = $3,
         resolucion_rango_desde = $4, resolucion_rango_hasta = $5,
         resolucion_fecha_desde = $6, resolucion_fecha_hasta = $7
         WHERE id = $1",
    )
    .bind(empresa_id)
    .bind("18760000001")
    .bind("SETT")
    .bind(1_i64)
    .bind(5000_i64)
    .bind(NaiveDate::from_ymd_opt(2024, 1, 1).unwrap())
    .bind(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap())
    .execute(admin)
    .await
    .expect("resolucion");
    let nonce = [0_u8; 12];
    sqlx::query(
        "INSERT INTO secretos_empresa (empresa_id, tipo, valor_cifrado, nonce)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (empresa_id, tipo) DO NOTHING",
    )
    .bind(empresa_id)
    .bind(TipoSecreto::MatiasToken.como_str())
    .bind(vec![0_u8; 16])
    .bind(nonce.as_slice())
    .execute(admin)
    .await
    .expect("token");
}

pub async fn sembrar_solo_resolucion(admin: &PgPool, empresa_id: Uuid) {
    sqlx::query(
        "UPDATE empresas SET resolucion_numero = $2, resolucion_prefijo = $3,
         resolucion_rango_desde = $4, resolucion_rango_hasta = $5,
         resolucion_fecha_desde = $6, resolucion_fecha_hasta = $7
         WHERE id = $1",
    )
    .bind(empresa_id)
    .bind("18760000001")
    .bind("SETT")
    .bind(1_i64)
    .bind(5000_i64)
    .bind(NaiveDate::from_ymd_opt(2024, 1, 1).unwrap())
    .bind(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap())
    .execute(admin)
    .await
    .expect("resolucion sin token");
}

pub async fn sembrar_resolucion_nota_credito(
    admin: &PgPool,
    empresa_id: Uuid,
    numero: &str,
    prefijo: &str,
) {
    sqlx::query(
        "UPDATE empresas SET resolucion_nc_numero = $2, resolucion_nc_prefijo = $3,
         resolucion_nc_rango_desde = $4, resolucion_nc_rango_hasta = $5,
         resolucion_nc_fecha_desde = $6, resolucion_nc_fecha_hasta = $7
         WHERE id = $1",
    )
    .bind(empresa_id)
    .bind(numero)
    .bind(prefijo)
    .bind(1_i64)
    .bind(5000_i64)
    .bind(NaiveDate::from_ymd_opt(2024, 1, 1).unwrap())
    .bind(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap())
    .execute(admin)
    .await
    .expect("resolucion nota credito");
}

pub async fn sembrar_resolucion_nota_debito(
    admin: &PgPool,
    empresa_id: Uuid,
    numero: &str,
    prefijo: &str,
) {
    sembrar_resolucion_nota_debito_con_fechas(
        admin,
        empresa_id,
        numero,
        prefijo,
        NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
        NaiveDate::from_ymd_opt(2027, 12, 31).unwrap(),
    )
    .await;
}

pub async fn sembrar_resolucion_nota_debito_con_fechas(
    admin: &PgPool,
    empresa_id: Uuid,
    numero: &str,
    prefijo: &str,
    fecha_desde: NaiveDate,
    fecha_hasta: NaiveDate,
) {
    sqlx::query(
        "UPDATE empresas SET resolucion_nd_numero = $2, resolucion_nd_prefijo = $3,
         resolucion_nd_rango_desde = $4, resolucion_nd_rango_hasta = $5,
         resolucion_nd_fecha_desde = $6, resolucion_nd_fecha_hasta = $7
         WHERE id = $1",
    )
    .bind(empresa_id)
    .bind(numero)
    .bind(prefijo)
    .bind(1_i64)
    .bind(5000_i64)
    .bind(fecha_desde)
    .bind(fecha_hasta)
    .execute(admin)
    .await
    .expect("resolucion nota debito");
}
