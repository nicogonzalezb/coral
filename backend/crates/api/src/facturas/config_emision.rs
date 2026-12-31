use axum::http::StatusCode;
use coral_domain::Ambiente;
use coral_infra::configuracion_emision::{ConfiguracionEmision, ResolucionEmpresa};

use super::errores::ErrorApi;

pub fn exigir_config_emision(config: &ConfiguracionEmision) -> Result<ResolucionEmpresa, ErrorApi> {
    if !config.tiene_conexion_matias() {
        return Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "provider_token_missing",
            "Falta configurar el token del proveedor de facturación.",
        ));
    }
    config.resolucion.clone().ok_or(ErrorApi::ConCodigo(
        StatusCode::CONFLICT,
        "provider_config_incomplete",
        "Falta configurar la resolución de numeración.",
    ))
}

pub fn exigir_config_emision_nota_credito(
    config: &ConfiguracionEmision,
) -> Result<ResolucionEmpresa, ErrorApi> {
    if !config.tiene_conexion_matias() {
        return Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "provider_token_missing",
            "Falta configurar el token del proveedor de facturación.",
        ));
    }
    if let Some(resolucion_nc) = &config.resolucion_nota_credito {
        return Ok(resolucion_nc.clone());
    }
    if config.ambiente == Ambiente::Produccion {
        tracing::warn!(
            operacion = "exigir_config_emision_nota_credito",
            empresa_id = %config.empresa_id,
            ambiente = config.ambiente.como_db(),
            "emision de nota credito rechazada en produccion por ausencia de resolucion dedicada tipo 5"
        );
        return Err(ErrorApi::ConCodigo(
            StatusCode::UNPROCESSABLE_ENTITY,
            "credit_note_resolution_missing",
            "Falta configurar una resolución habilitada para notas crédito (tipo 5 / CN15) en producción.",
        ));
    }
    let resolucion = config.resolucion.clone().ok_or(ErrorApi::ConCodigo(
        StatusCode::CONFLICT,
        "provider_config_incomplete",
        "Falta configurar la resolución de numeración.",
    ))?;
    tracing::warn!(
        operacion = "exigir_config_emision_nota_credito",
        empresa_id = %config.empresa_id,
        ambiente = config.ambiente.como_db(),
        prefijo_fev = %resolucion.prefijo,
        numero_fev = %resolucion.numero,
        "reutilizando resolucion FEV en sandbox por ausencia de resolucion dedicada para notas credito"
    );
    Ok(resolucion)
}

pub fn exigir_config_emision_nota_debito(
    config: &ConfiguracionEmision,
) -> Result<ResolucionEmpresa, ErrorApi> {
    if !config.tiene_conexion_matias() {
        return Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "provider_token_missing",
            "Falta configurar el token del proveedor de facturación.",
        ));
    }
    if let Some(resolucion_nd) = &config.resolucion_nota_debito {
        return Ok(resolucion_nd.clone());
    }
    if config.ambiente == Ambiente::Produccion {
        tracing::warn!(
            operacion = "exigir_config_emision_nota_debito",
            empresa_id = %config.empresa_id,
            ambiente = config.ambiente.como_db(),
            "emision de nota debito rechazada en produccion por ausencia de resolucion dedicada tipo 4"
        );
        return Err(ErrorApi::ConCodigo(
            StatusCode::UNPROCESSABLE_ENTITY,
            "debit_note_resolution_missing",
            "Falta configurar una resolución habilitada para notas débito (tipo 4 / CN15) en producción.",
        ));
    }
    let resolucion = config.resolucion.clone().ok_or(ErrorApi::ConCodigo(
        StatusCode::CONFLICT,
        "provider_config_incomplete",
        "Falta configurar la resolución de numeración.",
    ))?;
    tracing::warn!(
        operacion = "exigir_config_emision_nota_debito",
        empresa_id = %config.empresa_id,
        ambiente = config.ambiente.como_db(),
        prefijo_fev = %resolucion.prefijo,
        numero_fev = %resolucion.numero,
        "reutilizando resolucion FEV en sandbox por ausencia de resolucion dedicada para notas debito"
    );
    Ok(resolucion)
}

pub fn exigir_token_historial(config: &ConfiguracionEmision) -> Result<(), ErrorApi> {
    if !config.tiene_conexion_matias() {
        return Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "provider_token_missing",
            "Falta configurar el token del proveedor de facturación.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use uuid::Uuid;

    use super::*;

    fn resolucion(numero: &str, prefijo: &str) -> ResolucionEmpresa {
        ResolucionEmpresa {
            numero: numero.to_owned(),
            prefijo: prefijo.to_owned(),
            rango_desde: 1,
            rango_hasta: 1000,
            fecha_desde: NaiveDate::from_ymd_opt(2025, 1, 1).expect("fecha"),
            fecha_hasta: NaiveDate::from_ymd_opt(2027, 12, 31).expect("fecha"),
        }
    }

    fn config_base(ambiente: Ambiente) -> ConfiguracionEmision {
        ConfiguracionEmision {
            empresa_id: Uuid::new_v4(),
            nit: "900123456".to_owned(),
            dv: "7".to_owned(),
            razon_social: "Empresa Demo SAS".to_owned(),
            ambiente,
            matias_client_uuid: None,
            resolucion: Some(resolucion("18760000001", "SETT")),
            resolucion_nota_credito: None,
            resolucion_nota_debito: None,
            tiene_token_matias: true,
            modo_casa_software: false,
            casa_software_disponible: false,
        }
    }

    #[test]
    fn usa_resolucion_nc_dedicada_en_sandbox_y_produccion() {
        for ambiente in [Ambiente::Habilitacion, Ambiente::Produccion] {
            let mut config = config_base(ambiente);
            config.resolucion_nota_credito = Some(resolucion("18769999999", "NC"));
            let elegida = exigir_config_emision_nota_credito(&config).expect("resolucion nc");
            assert_eq!(elegida.numero, "18769999999");
            assert_eq!(elegida.prefijo, "NC");
        }
    }

    #[test]
    fn en_produccion_sin_resolucion_nc_rechaza_con_422() {
        let config = config_base(Ambiente::Produccion);
        let err = exigir_config_emision_nota_credito(&config).expect_err("debe fallar");
        match err {
            ErrorApi::ConCodigo(status, codigo, _) => {
                assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
                assert_eq!(codigo, "credit_note_resolution_missing");
            }
            _ => panic!("error inesperado"),
        }
    }

    #[test]
    fn en_sandbox_sin_resolucion_nc_reutiliza_resolucion_fev() {
        let config = config_base(Ambiente::Habilitacion);
        let elegida = exigir_config_emision_nota_credito(&config).expect("fallback fev");
        assert_eq!(elegida.numero, "18760000001");
        assert_eq!(elegida.prefijo, "SETT");
    }

    #[test]
    fn usa_resolucion_nd_dedicada_en_sandbox_y_produccion() {
        for ambiente in [Ambiente::Habilitacion, Ambiente::Produccion] {
            let mut config = config_base(ambiente);
            config.resolucion_nota_debito = Some(resolucion("18768888888", "ND"));
            let elegida = exigir_config_emision_nota_debito(&config).expect("resolucion nd");
            assert_eq!(elegida.numero, "18768888888");
            assert_eq!(elegida.prefijo, "ND");
        }
    }

    #[test]
    fn en_produccion_sin_resolucion_nd_rechaza_con_422() {
        let config = config_base(Ambiente::Produccion);
        let err = exigir_config_emision_nota_debito(&config).expect_err("debe fallar");
        match err {
            ErrorApi::ConCodigo(status, codigo, _) => {
                assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
                assert_eq!(codigo, "debit_note_resolution_missing");
            }
            _ => panic!("error inesperado"),
        }
    }

    #[test]
    fn en_sandbox_sin_resolucion_nd_reutiliza_resolucion_fev() {
        let config = config_base(Ambiente::Habilitacion);
        let elegida = exigir_config_emision_nota_debito(&config).expect("fallback fev");
        assert_eq!(elegida.numero, "18760000001");
        assert_eq!(elegida.prefijo, "SETT");
    }
}
