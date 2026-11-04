use std::collections::HashSet;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RiveAsset {
    pub id: String,
    pub file_name: String,
    pub category: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkiaOpDef {
    pub op: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionManifest {
    pub version: String,
    pub rive_assets: Vec<RiveAsset>,
    pub skia_ops: Vec<SkiaOpDef>,
}

impl Default for MotionManifest {
    fn default() -> Self {
        Self {
            version: "v3.0".to_string(),
            rive_assets: vec![
                RiveAsset {
                    id: "arrow_bounce".to_string(),
                    file_name: "arrow_bounce.riv".to_string(),
                    category: "indicator".to_string(),
                    description: "Panah penunjuk animasi melompat vertikal".to_string(),
                },
                RiveAsset {
                    id: "subscribe_pill".to_string(),
                    file_name: "subscribe_pill.riv".to_string(),
                    category: "cta".to_string(),
                    description: "Tombol interaktif ajakan follow/subscribe".to_string(),
                },
                RiveAsset {
                    id: "confetti_burst".to_string(),
                    file_name: "confetti_burst.riv".to_string(),
                    category: "celebration".to_string(),
                    description: "Partikel konfeti selebrasi momen klimaks".to_string(),
                },
                RiveAsset {
                    id: "lower_third".to_string(),
                    file_name: "lower_third.riv".to_string(),
                    category: "overlay".to_string(),
                    description: "Plat nama atau topik presenter di bagian bawah".to_string(),
                },
                RiveAsset {
                    id: "fire_emoji".to_string(),
                    file_name: "fire_emoji.riv".to_string(),
                    category: "reaction".to_string(),
                    description: "Efek api membara untuk poin mengejutkan/pedas".to_string(),
                },
                RiveAsset {
                    id: "like_counter".to_string(),
                    file_name: "like_counter.riv".to_string(),
                    category: "reaction".to_string(),
                    description: "Penghitung angka like dengan icon hati meledak".to_string(),
                },
            ],
            skia_ops: vec![
                SkiaOpDef {
                    op: "draw_pill_highlight".to_string(),
                    description: "Sorotan pill berujung tumpul di belakang kata penting".to_string(),
                },
                SkiaOpDef {
                    op: "draw_underline".to_string(),
                    description: "Garis bawah aksen dinamis animasi sapuan".to_string(),
                },
                SkiaOpDef {
                    op: "draw_rect".to_string(),
                    description: "Kotak persegi latar belakang teks".to_string(),
                },
                SkiaOpDef {
                    op: "draw_circle".to_string(),
                    description: "Lingkaran penanda atau fokus fokus kamera".to_string(),
                },
            ],
        }
    }
}

impl MotionManifest {
    pub fn new() -> Self {
        Self::default()
    }

    /// Menghitung SHA-256 digest katalog manifest untuk cache invalidation (§7.4)
    pub fn digest(&self) -> String {
        let serialized = serde_json::to_string(self).unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(serialized.as_bytes());
        format!("{:x}", hasher.finalize())
    }

    /// Set aset .riv yang valid untuk referensial check
    pub fn valid_asset_set(&self) -> HashSet<String> {
        self.rive_assets.iter().map(|a| a.file_name.clone()).collect()
    }

    /// Periksa apakah asset .riv terdaftar
    pub fn is_asset_registered(&self, asset_file: &str) -> bool {
        self.rive_assets.iter().any(|a| a.file_name == asset_file)
    }

    /// Ringkasan manifest singkat untuk disematkan dalam prompt user
    pub fn summary_value(&self) -> Value {
        let assets: Vec<Value> = self
            .rive_assets
            .iter()
            .map(|a| {
                json!({
                    "file": a.file_name,
                    "desc": a.description
                })
            })
            .collect();

        let ops: Vec<String> = self.skia_ops.iter().map(|o| o.op.clone()).collect();

        json!({
            "digest": &self.digest()[..12],
            "allowed_rive_assets": assets,
            "allowed_skia_ops": ops
        })
    }
}
