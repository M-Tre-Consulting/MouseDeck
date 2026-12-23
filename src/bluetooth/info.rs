use serde::{Deserialize, Serialize};

use crate::drivers::definition::DeviceDefinition;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BluetoothDeviceInfo {
    pub address: String,
    pub name: String,
    pub alias: String,
    pub icon: String,
    pub connected: bool,
    pub paired: bool,
    pub trusted: bool,
    pub blocked: bool,
    pub adapter: String,
    pub modalias: String,
    pub vendor_id: Option<String>,
    pub product_id: Option<String>,
    pub battery_percentage: Option<u8>,
    /// Definizione corrispondente, assente per i dispositivi non supportati.
    pub driver_id: Option<String>,
}

impl BluetoothDeviceInfo {
    pub fn new(address: String, name: String, definition: Option<&DeviceDefinition>) -> Self {
        Self {
            address,
            alias: name.clone(),
            name,
            icon: "input-mouse".to_string(),
            connected: false,
            paired: false,
            trusted: false,
            blocked: false,
            adapter: definition
                .and_then(|d| d.info.connection.clone())
                .unwrap_or_else(|| "hci0".to_string()),
            modalias: String::new(),
            vendor_id: definition.map(|d| d.matching.vendor.clone()),
            product_id: definition.and_then(|d| d.matching.products.first().cloned()),
            battery_percentage: None,
            driver_id: definition.map(|d| d.id.clone()),
        }
    }
}
