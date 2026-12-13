use serde::{Deserialize, Serialize};

use super::iva::IvaSolicitado;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormaPago {
    Cash,
    Credit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetodoPago {
    Cash,
    #[serde(rename = "bank_transfer")]
    BankTransfer,
    Card,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoOrganizacion {
    Company,
    Person,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClienteBorrador {
    pub document_type: String,
    pub document_number: String,
    pub name: String,
    pub email: String,
    pub address: String,
    pub city: String,
    pub phone: String,
    pub dv: String,
    pub type_organization: TipoOrganizacion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemBorrador {
    pub description: String,
    pub quantity: String,
    pub unit_price: String,
    pub discount_percent: String,
    pub tax_percent: IvaSolicitado,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Borrador {
    pub issue_date: String,
    pub due_date: Option<String>,
    pub currency: String,
    pub payment_form: FormaPago,
    pub payment_method: MetodoPago,
    pub customer: ClienteBorrador,
    pub items: Vec<ItemBorrador>,
    pub notes: String,
}
