//! The graphics quality preset (Settings -> Upscaling & Quality): one pick
//! sets every graphics-detail key of larp's settings.ini. Output size,
//! upscaler, sharpening, frame rate, frame generation, motion blur, gamma
//! and exposure are not graphics detail and are never touched.

use crate::ini::IniKey;

/// The dropdown's presets: the game's own values, then Ultra to Very low.
pub const NAMES: [&str; 6] = ["Game default", "Ultra", "High", "Medium", "Low", "Very low"];

/// The quality level names a detail key takes, low to ultra.
const LEVELS: [&str; 4] = ["low", "medium", "high", "ultra"];

/// The level name each preset gives a key with [`LEVELS`] (Ultra, High,
/// Medium, Low, Very low).
const LEVEL_OF: [&str; 5] = ["ultra", "high", "medium", "low", "low"];

/// Detail keys whose values are not level names: their value for Ultra,
/// High, Medium, Low and Very low.
const FIXED: &[(&str, [&str; 5])] = &[
    ("rt_lod_light_shadows", ["on", "on", "off", "off", "off"]),
    ("rt_dynamic_shadows", ["on", "on", "off", "off", "off"]),
    ("shadow_long_shadows", ["on", "on", "on", "off", "off"]),
    ("shadow_particle_shadows", ["on", "on", "off", "off", "off"]),
    ("shadow_alpha_tinted_shadows", ["on", "on", "on", "off", "off"]),
    ("tree_tessellation_enabled", ["on", "on", "on", "off", "off"]),
    ("water_reflection_ssr", ["on", "on", "on", "off", "off"]),
    ("volumetrics_raymarch_resolution_unclamped", ["on", "off", "off", "off", "off"]),
    ("directional_screen_space_shadow_quality", ["3", "2", "1", "0", "0"]),
    ("world_height_shadow_quality", ["3", "2", "1", "0", "0"]),
    ("ssro_sample_count", ["8", "4", "2", "1", "1"]),
    ("grass_lod", ["1.5", "1", "0.75", "0.5", "0.25"]),
    ("object_detail_distance", ["1.5", "1", "1", "0.75", "0.5"]),
    ("texture_detail", ["full", "full", "full", "full", "1 level down"]),
];

/// Keys with level names that are not graphics detail, or that no preset
/// should move.
const SKIP: &[&str] = &["graphics_quality_preset", "hair_gpu_memory_budget", "texture_streaming_quality"];

/// Whether `k` offers every value in `want`.
fn offers(k: &IniKey, want: &[&str]) -> bool {
    want.iter().all(|w| k.values.iter().any(|v| v == w))
}

/// The keys and values preset `at` of [`NAMES`] writes, among the keys
/// settings.ini lists. "Game default" puts every key the others set back to
/// `default`.
pub fn plan(keys: &[IniKey], at: usize) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for k in keys {
        if SKIP.contains(&k.key.as_str()) {
            continue;
        }
        let values: Option<[&str; 5]> = match FIXED.iter().find(|(name, _)| *name == k.key) {
            Some((_, v)) if offers(k, v) => Some(*v),
            Some(_) => None,
            None if offers(k, &LEVELS) => Some(LEVEL_OF),
            None => None,
        };
        let Some(values) = values else { continue };
        let value = if at == 0 { "default" } else { values[(at - 1).min(4)] };
        out.push((k.key.clone(), value.to_owned()));
    }
    out
}

/// The preset of [`NAMES`] every key is at, if one.
pub fn current<'a>(keys: &[IniKey], get: impl Fn(&str) -> &'a str) -> Option<usize> {
    (0..NAMES.len()).find(|&at| {
        let p = plan(keys, at);
        !p.is_empty() && p.iter().all(|(k, v)| get(k) == v)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str, values: &[&str]) -> IniKey {
        IniKey {
            section: "untested".into(),
            key: name.into(),
            label: String::new(),
            help: String::new(),
            values: values.iter().map(|v| (*v).to_owned()).collect(),
        }
    }

    fn keys() -> Vec<IniKey> {
        let lv = ["default", "low", "medium", "high", "ultra"];
        vec![
            key("volumetrics_quality", &lv),
            key("graphics_quality_preset", &["default", "0", "1", "2", "3"]),
            key("hair_gpu_memory_budget", &lv),
            key("grass_lod", &["default", "0.25", "0.5", "0.75", "1", "1.5", "2", "4"]),
            key("rt_dynamic_shadows", &["default", "off", "on"]),
            key("upscaler_mode", &["default", "native", "quality", "balanced"]),
            key("resolution", &["default", "2560x1440"]),
            key("texture_detail", &["default", "full", "1 level down", "2 levels down"]),
        ]
    }

    #[test]
    fn presets_set_detail_and_leave_output_and_upscaler_alone() {
        let ks = keys();
        let low = plan(&ks, 4);
        let get = |k: &str| low.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("volumetrics_quality"), Some("low"));
        assert_eq!(get("grass_lod"), Some("0.5"));
        assert_eq!(get("rt_dynamic_shadows"), Some("off"));
        assert_eq!(get("texture_detail"), Some("full"));
        assert_eq!(get("upscaler_mode"), None);
        assert_eq!(get("resolution"), None);
        assert_eq!(get("graphics_quality_preset"), None);
        assert_eq!(get("hair_gpu_memory_budget"), None);
        let very_low = plan(&ks, 5);
        assert!(very_low.contains(&("texture_detail".into(), "1 level down".into())));
        assert!(plan(&ks, 0).iter().all(|(_, v)| v == "default"));
    }

    #[test]
    fn current_finds_the_preset_in_force() {
        let ks = keys();
        let high = plan(&ks, 2);
        let at = current(&ks, |k| high.iter().find(|(n, _)| n == k).map_or("default", |(_, v)| v.as_str()));
        assert_eq!(at, Some(2));
        assert_eq!(current(&ks, |_| "default"), Some(0));
        assert_eq!(current(&ks, |k| if k == "grass_lod" { "4" } else { "default" }), None);
    }
}
