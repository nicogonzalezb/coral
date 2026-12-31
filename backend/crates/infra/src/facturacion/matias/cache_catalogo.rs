use std::collections::HashMap;
use std::time::{Duration, Instant};

use coral_domain::Ambiente;

use super::super::{MotivoCorreccion, RegimenContable};

const VIGENCIA_REGIMENES_CONTABLES: Duration = Duration::from_secs(5 * 60);

struct RegimenesGuardados {
    regimenes: Vec<RegimenContable>,
    guardados_en: Instant,
}

pub struct CacheCatalogosMatias {
    monedas_cop: HashMap<String, String>,
    identidades: HashMap<String, HashMap<String, String>>,
    motivos_correccion: HashMap<(&'static str, String), Vec<MotivoCorreccion>>,
    regimenes_contables: HashMap<(&'static str, String), RegimenesGuardados>,
    vigencia_regimenes_contables: Duration,
}

impl Default for CacheCatalogosMatias {
    fn default() -> Self {
        Self {
            monedas_cop: HashMap::new(),
            identidades: HashMap::new(),
            motivos_correccion: HashMap::new(),
            regimenes_contables: HashMap::new(),
            vigencia_regimenes_contables: VIGENCIA_REGIMENES_CONTABLES,
        }
    }
}

impl CacheCatalogosMatias {
    #[cfg(any(test, feature = "pruebas"))]
    pub fn con_vigencia_regimenes_para_pruebas(vigencia: Duration) -> Self {
        Self {
            vigencia_regimenes_contables: vigencia,
            ..Self::default()
        }
    }

    pub fn id_moneda_cop(&self, base_url: &str) -> Option<String> {
        self.monedas_cop.get(base_url).cloned()
    }

    pub fn guardar_moneda_cop(&mut self, base_url: String, id: String) {
        self.monedas_cop.insert(base_url, id);
    }

    pub fn id_identidad(&self, base_url: &str, codigo_dian: &str) -> Option<String> {
        self.identidades
            .get(base_url)
            .and_then(|mapa| mapa.get(codigo_dian).cloned())
    }

    pub fn guardar_identidad(&mut self, base_url: String, codigo_dian: String, id: String) {
        self.identidades
            .entry(base_url)
            .or_default()
            .insert(codigo_dian, id);
    }

    pub fn motivos_correccion(
        &self,
        ambiente: Ambiente,
        base_url: &str,
    ) -> Option<Vec<MotivoCorreccion>> {
        self.motivos_correccion
            .get(&(ambiente.como_api(), base_url.to_owned()))
            .cloned()
    }

    pub fn guardar_motivos_correccion(
        &mut self,
        ambiente: Ambiente,
        base_url: String,
        motivos: Vec<MotivoCorreccion>,
    ) {
        self.motivos_correccion
            .insert((ambiente.como_api(), base_url), motivos);
    }

    pub fn regimenes_contables(
        &self,
        ambiente: Ambiente,
        base_url: &str,
    ) -> Option<Vec<RegimenContable>> {
        self.regimenes_contables
            .get(&(ambiente.como_api(), base_url.to_owned()))
            .filter(|guardados| {
                guardados.guardados_en.elapsed() < self.vigencia_regimenes_contables
            })
            .map(|guardados| guardados.regimenes.clone())
    }

    pub fn guardar_regimenes_contables(
        &mut self,
        ambiente: Ambiente,
        base_url: String,
        regimenes: Vec<RegimenContable>,
    ) {
        self.regimenes_contables.insert(
            (ambiente.como_api(), base_url),
            RegimenesGuardados {
                regimenes,
                guardados_en: Instant::now(),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn motivo_de_prueba(id: &str, description: &str) -> MotivoCorreccion {
        MotivoCorreccion {
            id: id.to_owned(),
            document_id: 5,
            code: id.to_owned(),
            description: description.to_owned(),
        }
    }

    #[test]
    fn mismo_ambiente_distinta_base_url_no_comparten_cache() {
        let mut cache = CacheCatalogosMatias::default();
        let motivos_a = vec![motivo_de_prueba("1", "Servidor A")];
        let motivos_b = vec![motivo_de_prueba("2", "Servidor B")];

        cache.guardar_motivos_correccion(
            Ambiente::Produccion,
            "https://a.ejemplo.com".to_owned(),
            motivos_a.clone(),
        );

        assert!(cache
            .motivos_correccion(Ambiente::Produccion, "https://b.ejemplo.com")
            .is_none());

        cache.guardar_motivos_correccion(
            Ambiente::Produccion,
            "https://b.ejemplo.com".to_owned(),
            motivos_b.clone(),
        );

        assert_eq!(
            cache.motivos_correccion(Ambiente::Produccion, "https://a.ejemplo.com"),
            Some(motivos_a)
        );
        assert_eq!(
            cache.motivos_correccion(Ambiente::Produccion, "https://b.ejemplo.com"),
            Some(motivos_b)
        );
    }

    #[test]
    fn distinto_ambiente_misma_base_url_no_comparten_cache() {
        let mut cache = CacheCatalogosMatias::default();
        let motivos_hab = vec![motivo_de_prueba("1", "Habilitacion")];
        let motivos_prod = vec![motivo_de_prueba("2", "Produccion")];
        let url = "https://api.ejemplo.com";

        cache.guardar_motivos_correccion(
            Ambiente::Habilitacion,
            url.to_owned(),
            motivos_hab.clone(),
        );

        assert!(cache
            .motivos_correccion(Ambiente::Produccion, url)
            .is_none());

        cache.guardar_motivos_correccion(
            Ambiente::Produccion,
            url.to_owned(),
            motivos_prod.clone(),
        );

        assert_eq!(
            cache.motivos_correccion(Ambiente::Habilitacion, url),
            Some(motivos_hab)
        );
        assert_eq!(
            cache.motivos_correccion(Ambiente::Produccion, url),
            Some(motivos_prod)
        );
    }

    #[test]
    fn mismo_ambiente_y_misma_base_url_devuelven_valor_cacheado() {
        let mut cache = CacheCatalogosMatias::default();
        let motivos = vec![motivo_de_prueba("7", "Devolucion")];
        let url = "https://api.ejemplo.com";

        cache.guardar_motivos_correccion(Ambiente::Produccion, url.to_owned(), motivos.clone());

        assert_eq!(
            cache.motivos_correccion(Ambiente::Produccion, url),
            Some(motivos)
        );
    }

    #[test]
    fn regimenes_contables_aislados_por_ambiente_y_base_url() {
        let mut cache = CacheCatalogosMatias::default();
        let regimenes_hab_a = vec![RegimenContable {
            code: "48".to_owned(),
            description: "Responsable de IVA".to_owned(),
        }];
        let regimenes_prod_a = vec![RegimenContable {
            code: "49".to_owned(),
            description: "No responsable de IVA".to_owned(),
        }];
        let regimenes_prod_b = vec![RegimenContable {
            code: "O-47".to_owned(),
            description: "Regimen Simple".to_owned(),
        }];
        let url_a = "https://a.ejemplo.com";
        let url_b = "https://b.ejemplo.com";

        cache.guardar_regimenes_contables(
            Ambiente::Habilitacion,
            url_a.to_owned(),
            regimenes_hab_a.clone(),
        );
        assert!(cache
            .regimenes_contables(Ambiente::Produccion, url_a)
            .is_none());
        assert!(cache
            .regimenes_contables(Ambiente::Habilitacion, url_b)
            .is_none());

        cache.guardar_regimenes_contables(
            Ambiente::Produccion,
            url_a.to_owned(),
            regimenes_prod_a.clone(),
        );
        cache.guardar_regimenes_contables(
            Ambiente::Produccion,
            url_b.to_owned(),
            regimenes_prod_b.clone(),
        );

        assert_eq!(
            cache.regimenes_contables(Ambiente::Habilitacion, url_a),
            Some(regimenes_hab_a)
        );
        assert_eq!(
            cache.regimenes_contables(Ambiente::Produccion, url_a),
            Some(regimenes_prod_a)
        );
        assert_eq!(
            cache.regimenes_contables(Ambiente::Produccion, url_b),
            Some(regimenes_prod_b)
        );
    }
}
