use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use coral_domain::administracion::nit_sin_digito_verificacion;
use coral_domain::Ambiente;
use serde_json::{json, Value};
use url::form_urlencoded;
use uuid::Uuid;
use zeroize::Zeroizing;

use super::super::{
    AprovisionadorProveedor, ErrorCasaSoftware, ErrorProveedor, SolicitudSubcuenta, Subcuenta,
};
use super::cliente::ClienteMatias;
use super::credenciales_plataforma::{CredencialPlataforma, CredencialesCasaSoftware};
use super::fabrica::ConexionMatias;
use super::transporte::{Peticion, RespuestaHttp};

const MAX_PAGINAS: u64 = 20;
const MAX_NOMBRE: usize = 100;
const NOMBRE_USUARIO: &str = "Administrador";
const APELLIDO_USUARIO: &str = "Coral";

pub struct AdaptadorCasaSoftware {
    credenciales: Arc<CredencialesCasaSoftware>,
    conexion: ConexionMatias,
    empresas_principales: tokio::sync::Mutex<HashMap<&'static str, Uuid>>,
}

impl AdaptadorCasaSoftware {
    pub(super) fn nuevo(
        credenciales: Arc<CredencialesCasaSoftware>,
        conexion: ConexionMatias,
    ) -> Self {
        Self {
            credenciales,
            conexion,
            empresas_principales: tokio::sync::Mutex::new(HashMap::new()),
        }
    }

    fn credencial(&self, ambiente: Ambiente) -> Result<&CredencialPlataforma, ErrorCasaSoftware> {
        self.credenciales
            .para(ambiente)
            .ok_or(ErrorCasaSoftware::NoConfigurada)
    }

    fn cliente_plataforma(
        &self,
        ambiente: Ambiente,
        empresa_id: Uuid,
    ) -> Result<ClienteMatias, ErrorCasaSoftware> {
        let token = self.credencial(ambiente)?.token.clone();
        self.conexion
            .cliente(ambiente, empresa_id, token, None)
            .map_err(error_de_transporte)
    }

    async fn empresa_principal(
        &self,
        cliente: &ClienteMatias,
        ambiente: Ambiente,
    ) -> Result<Uuid, ErrorCasaSoftware> {
        if let Some(uuid) = self.credencial(ambiente)?.empresa_principal {
            return Ok(uuid);
        }
        let mut conocidas = self.empresas_principales.lock().await;
        if let Some(uuid) = conocidas.get(ambiente.como_db()) {
            return Ok(*uuid);
        }
        let mut peticion = Peticion::get("consultar_empresa_principal", "/company", "/company");
        let respuesta = enviar(cliente, &mut peticion).await?;
        let uuid = interpretar_empresa_principal(&respuesta)?;
        conocidas.insert(ambiente.como_db(), uuid);
        Ok(uuid)
    }
}

#[async_trait]
impl AprovisionadorProveedor for AdaptadorCasaSoftware {
    async fn buscar_subcuentas(
        &self,
        ambiente: Ambiente,
        empresa_id: Uuid,
        nit: &str,
    ) -> Result<Vec<Subcuenta>, ErrorCasaSoftware> {
        let cliente = self.cliente_plataforma(ambiente, empresa_id)?;
        let mut encontradas = Vec::new();
        for activa in [true, false] {
            encontradas.extend(buscar_por_relacion(&cliente, nit, activa).await?);
        }
        let encontradas = deduplicar_subcuentas(encontradas);
        tracing::info!(
            operacion = "buscar_subcuentas_matias",
            empresa_id = %empresa_id,
            coincidencias = encontradas.len(),
            "busqueda de subcuentas completada"
        );
        Ok(encontradas)
    }

    async fn crear_subcuenta(
        &self,
        ambiente: Ambiente,
        empresa_id: Uuid,
        solicitud: &SolicitudSubcuenta,
    ) -> Result<Uuid, ErrorCasaSoftware> {
        let cliente = self.cliente_plataforma(ambiente, empresa_id)?;
        let principal = self.empresa_principal(&cliente, ambiente).await?;
        let mut peticion = Peticion::post_json(
            "crear_subcuenta_matias",
            "/company/{uuid}/customer",
            format!("/company/{principal}/customer"),
            cuerpo_subcuenta(solicitud)?,
        );
        let respuesta = enviar(&cliente, &mut peticion).await?;
        let creada = interpretar_creacion(&respuesta)?;
        tracing::info!(
            operacion = "crear_subcuenta_matias",
            empresa_id = %empresa_id,
            "subcuenta creada en Matias"
        );
        Ok(creada)
    }
}

async fn enviar(
    cliente: &ClienteMatias,
    peticion: &mut Peticion,
) -> Result<RespuestaHttp, ErrorCasaSoftware> {
    cliente.enviar(peticion).await.map_err(error_de_transporte)
}

fn error_de_transporte(error: ErrorProveedor) -> ErrorCasaSoftware {
    match error {
        ErrorProveedor::Limite { .. } => ErrorCasaSoftware::Limite,
        ErrorProveedor::RespuestaInvalida => ErrorCasaSoftware::RespuestaInvalida,
        _ => ErrorCasaSoftware::NoDisponible,
    }
}

fn exigir_exito(respuesta: &RespuestaHttp) -> Result<Value, ErrorCasaSoftware> {
    let error = match respuesta.estado {
        200 | 201 => {
            return serde_json::from_slice::<Value>(&respuesta.cuerpo)
                .ok()
                .filter(|cuerpo| cuerpo.get("success") != Some(&Value::Bool(false)))
                .ok_or(ErrorCasaSoftware::RespuestaInvalida)
        }
        401 => ErrorCasaSoftware::NoAutenticado,
        403 => ErrorCasaSoftware::NoAutorizado,
        404 => ErrorCasaSoftware::EmpresaPrincipalNoEncontrada,
        422 if indica_duplicado(&respuesta.cuerpo) => ErrorCasaSoftware::Duplicado,
        400 | 422 => ErrorCasaSoftware::DatosInvalidos,
        429 => ErrorCasaSoftware::Limite,
        _ => ErrorCasaSoftware::NoDisponible,
    };
    tracing::warn!(
        operacion = "casa_software_matias",
        status = respuesta.estado,
        codigo = error.codigo(),
        "Matias rechazo la operacion de Casa de Software"
    );
    Err(error)
}

fn indica_duplicado(cuerpo: &[u8]) -> bool {
    let Ok(cuerpo) = serde_json::from_slice::<Value>(cuerpo) else {
        return false;
    };
    let texto = cuerpo.to_string().to_lowercase();
    ["ya existe", "ya está registrado", "duplicad", "already"]
        .iter()
        .any(|marca| texto.contains(marca))
}

fn interpretar_empresa_principal(respuesta: &RespuestaHttp) -> Result<Uuid, ErrorCasaSoftware> {
    let cuerpo = exigir_exito(respuesta)?;
    let datos = cuerpo.pointer("/dataRecords/data");
    let registro = match datos {
        Some(Value::Array(registros)) if registros.len() == 1 => registros.first(),
        otro => otro,
    };
    registro
        .and_then(leer_uuid)
        .ok_or(ErrorCasaSoftware::RespuestaInvalida)
}

fn interpretar_creacion(respuesta: &RespuestaHttp) -> Result<Uuid, ErrorCasaSoftware> {
    exigir_exito(respuesta)?
        .get("dataRecords")
        .and_then(leer_uuid)
        .ok_or(ErrorCasaSoftware::RespuestaInvalida)
}

fn leer_uuid(registro: &Value) -> Option<Uuid> {
    Uuid::parse_str(registro.get("uuid")?.as_str()?).ok()
}

async fn buscar_por_relacion(
    cliente: &ClienteMatias,
    nit: &str,
    activa: bool,
) -> Result<Vec<Subcuenta>, ErrorCasaSoftware> {
    let buscado: String = form_urlencoded::byte_serialize(nit.as_bytes()).collect();
    let mut encontradas = Vec::new();
    for pagina in 1..=MAX_PAGINAS {
        let ruta = format!(
            "/company/customers?is_active={}&search={buscado}&page={pagina}",
            u8::from(activa)
        );
        let mut peticion = Peticion::get("listar_subcuentas_matias", "/company/customers", ruta);
        let respuesta = enviar(cliente, &mut peticion).await?;
        let (filas, ultima_pagina) = interpretar_pagina(&respuesta)?;
        for fila in filas.iter().filter(|fila| coincide_nit(fila, nit)) {
            encontradas.push(subcuenta(fila, activa)?);
        }
        if pagina >= ultima_pagina {
            return Ok(encontradas);
        }
    }
    Err(ErrorCasaSoftware::RespuestaInvalida)
}

fn interpretar_pagina(respuesta: &RespuestaHttp) -> Result<(Vec<Value>, u64), ErrorCasaSoftware> {
    let cuerpo = exigir_exito(respuesta)?;
    let filas = cuerpo
        .pointer("/dataRecords/data")
        .and_then(Value::as_array)
        .ok_or(ErrorCasaSoftware::RespuestaInvalida)?;
    let ultima_pagina = cuerpo
        .pointer("/dataRecords/last_page")
        .and_then(Value::as_u64)
        .ok_or(ErrorCasaSoftware::RespuestaInvalida)?;
    Ok((filas.clone(), ultima_pagina))
}

fn coincide_nit(fila: &Value, nit: &str) -> bool {
    let dni = match fila.get("dni") {
        Some(Value::String(texto)) => nit_sin_digito_verificacion(texto),
        Some(Value::Number(numero)) => nit_sin_digito_verificacion(&numero.to_string()),
        _ => None,
    };
    dni.as_deref() == Some(nit)
}

fn subcuenta(fila: &Value, listada_activa: bool) -> Result<Subcuenta, ErrorCasaSoftware> {
    let relacion_inactiva = fila
        .pointer("/company/active")
        .is_some_and(|valor| valor == &json!(0) || valor == &json!(false));
    Ok(Subcuenta {
        uuid: leer_uuid(fila).ok_or(ErrorCasaSoftware::RespuestaInvalida)?,
        correo: fila
            .get("email")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        activa: listada_activa && !relacion_inactiva,
    })
}

fn deduplicar_subcuentas(subcuentas: Vec<Subcuenta>) -> Vec<Subcuenta> {
    let mut indices: HashMap<Uuid, usize> = HashMap::new();
    let mut unicas: Vec<Subcuenta> = Vec::with_capacity(subcuentas.len());
    for subcuenta in subcuentas {
        if let Some(&indice) = indices.get(&subcuenta.uuid) {
            let existente = &mut unicas[indice];
            existente.activa = existente.activa || subcuenta.activa;
            if existente.correo.is_empty() && !subcuenta.correo.is_empty() {
                existente.correo = subcuenta.correo;
            }
        } else {
            indices.insert(subcuenta.uuid, unicas.len());
            unicas.push(subcuenta);
        }
    }
    unicas
}

fn cuerpo_subcuenta(solicitud: &SolicitudSubcuenta) -> Result<Vec<u8>, ErrorCasaSoftware> {
    let clave = Zeroizing::new(format!("Cr1-{}", Uuid::new_v4().simple()));
    let razon_social: String = solicitud.razon_social.chars().take(MAX_NOMBRE).collect();
    serde_json::to_vec(&json!({
        "first_name": NOMBRE_USUARIO,
        "last_name": APELLIDO_USUARIO,
        "company_name": razon_social,
        "email": solicitud.correo,
        "password": clave.as_str(),
        "password_confirmation": clave.as_str(),
        "dni": solicitud.nit,
    }))
    .map_err(|_| ErrorCasaSoftware::DatosInvalidos)
}
