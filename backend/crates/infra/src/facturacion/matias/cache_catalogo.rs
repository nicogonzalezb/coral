use std::collections::HashMap;

use coral_domain::Ambiente;

use super::super::MotivoCorreccion;

#[derive(Default)]
pub struct CacheCatalogosMatias {
    monedas_cop: HashMap<String, String>,
    identidades: HashMap<String, HashMap<String, String>>,
    motivos_correccion: HashMap<(&'static str, String), Vec<MotivoCorreccion>>,
}

impl CacheCatalogosMatias {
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
}
