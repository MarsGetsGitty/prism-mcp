use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::PrismError;
use crate::paths::display_clean_path;
use crate::types::ModLoader;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MmcPackFile {
    pub format_version: u32,
    #[serde(default)]
    pub components: Vec<PackComponent>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackComponent {
    pub uid: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub cached_name: Option<String>,
    #[serde(default)]
    pub important: bool,
    #[serde(default)]
    pub disabled: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PackSummary {
    pub mc_version: Option<String>,
    pub loader: ModLoader,
    pub loader_version: Option<String>,
}

pub fn read_mmc_pack(path: &Path) -> Result<MmcPackFile, PrismError> {
    let raw = std::fs::read_to_string(path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            PrismError::NotFound(format!("mmc-pack.json missing: {}", display_clean_path(path)))
        } else {
            PrismError::IoFailure {
                path: display_clean_path(path),
                source: err,
            }
        }
    })?;
    serde_json::from_str::<MmcPackFile>(&raw).map_err(|err| PrismError::ParseFailure {
        file: display_clean_path(path),
        detail: err.to_string(),
    })
}

pub fn summarize_pack(pack: &MmcPackFile) -> PackSummary {
    let mc_version = pack
        .components
        .iter()
        .find(|c| !c.disabled && c.uid == "net.minecraft")
        .and_then(|c| c.version.clone());

    let mut loader = ModLoader::Unknown;
    let mut loader_version = None;
    for comp in &pack.components {
        if comp.disabled {
            continue;
        }
        let detected = match comp.uid.as_str() {
            "net.minecraftforge" => Some(ModLoader::Forge),
            "net.neoforged" => Some(ModLoader::NeoForge),
            "net.fabricmc.fabric-loader" => Some(ModLoader::Fabric),
            "org.quiltmc.quilt-loader" => Some(ModLoader::Quilt),
            "com.mumfrey.liteloader" => Some(ModLoader::LiteLoader),
            _ => None,
        };
        if let Some(kind) = detected {
            loader = kind;
            loader_version = comp.version.clone();
            break;
        }
    }

    PackSummary {
        mc_version,
        loader,
        loader_version,
    }
}
