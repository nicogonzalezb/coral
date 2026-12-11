use std::collections::HashMap;

#[derive(Default)]
pub struct CacheCatalogosMatias {
    monedas_cop: HashMap<String, String>,
    identidades: HashMap<String, HashMap<String, String>>,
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
}
