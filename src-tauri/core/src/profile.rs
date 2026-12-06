//! Machine profiles: named sets of settings that make the virtual machine behave like a certain
//! device (firmware, travel, speeds, buffers, ports). The built-in profiles are JSON files in
//! `core/profiles/`; their id is the id of the matching device preset in KizamuBeam
//! (`presets/devices/<vendor>/<model>.json` → `vendor.model`), so a preset and its profile can be
//! found from each other.
//!
//! A profile only fills in `Config`: after applying it, every value can still be changed by hand,
//! and `Config::profile` merely remembers where the values came from.

use crate::config::Config;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::Path;

/// Profile used when nothing else is chosen
pub const DEFAULT_PROFILE: &str = "kizamubeam.virtual-machine";

/// Settings that belong to the computer running the VM, not to the emulated device. Applying a
/// profile keeps them unless the profile names them itself.
const HOST_KEYS: &[&str] = &[
    "lan",
    "telnetEnabled",
    "telnetPort",
    "wsEnabled",
    "wsPort",
    "serialEnabled",
    "laserWatts",
    "cameraEnabled",
    "cameraPort",
    "cameraMount",
    "cameraWidth",
    "cameraHeight",
    "cameraFps",
    "cameraLens",
    "ruidaEnabled",
    "ruidaPort",
    "ruidaJogPort",
    "ruidaMagic",
    "ruidaOrigin",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// Same as the id of KizamuBeam's device preset for this machine
    pub id: String,
    pub vendor: String,
    pub name: String,
    /// The behaviour was compared with a real device (otherwise it is taken from documentation
    /// and source code)
    #[serde(default)]
    pub verified: bool,
    /// Where the values come from
    #[serde(default)]
    pub source: String,
    /// Values for `Config` (camelCase keys); missing keys take the VM's defaults
    #[serde(default)]
    pub config: Map<String, Value>,
}

const BUILTIN: &[&str] = &[
    include_str!("../profiles/kizamubeam.virtual-machine.json"),
    include_str!("../profiles/generic.fluidnc.json"),
    include_str!("../profiles/generic.grbl.json"),
    include_str!("../profiles/generic.grbl-esp32.json"),
    include_str!("../profiles/generic.grblhal.json"),
    include_str!("../profiles/snapmaker.ray.json"),
];

/// Profiles shipped with the VM, the default first
pub fn builtin() -> Vec<Profile> {
    BUILTIN
        .iter()
        .map(|s| serde_json::from_str(s).expect("built-in profile is valid JSON"))
        .collect()
}

/// Built-in profiles plus the ones imported into `user_dir` (one JSON file each); an imported
/// profile with the id of a built-in one replaces it
pub fn all(user_dir: Option<&Path>) -> Vec<Profile> {
    let mut list = builtin();
    let Some(dir) = user_dir else { return list };
    let Ok(rd) = std::fs::read_dir(dir) else {
        return list;
    };
    let mut user: Vec<Profile> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|t| serde_json::from_str::<Profile>(&t).ok())
        .filter(|p| p.apply(&Config::default()).is_ok())
        .collect();
    user.sort_by(|a, b| (&a.vendor, &a.name).cmp(&(&b.vendor, &b.name)));
    for p in user {
        match list.iter_mut().find(|q| q.id == p.id) {
            Some(q) => *q = p,
            None => list.push(p),
        }
    }
    list
}

/// A built-in profile by id
pub fn find(id: &str) -> Option<Profile> {
    builtin().into_iter().find(|p| p.id == id)
}

/// File name for a profile in the user folder
pub fn file_name(id: &str) -> String {
    let safe: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{safe}.json")
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        // localised: {"de": …, "en": …}
        Value::Object(m) => m
            .get("en")
            .or_else(|| m.values().next())
            .and_then(|x| x.as_str())
            .map(str::to_string),
        _ => None,
    }
}

/// Profiles from a KizamuBeam device preset (`presets/devices/<vendor>/<model>.json` or an entry
/// of a pack's `devices` list), one per variant. Takes over what the preset knows (firmware, work
/// area, baud rate, ports, speeds, laser power); a built-in profile with the same id adds the
/// device's quirks on top.
pub fn from_preset(json: &str) -> Result<Vec<Profile>, String> {
    let p: Value = serde_json::from_str(json).map_err(|e| format!("No JSON: {e}"))?;
    let o = p.as_object().ok_or("A device preset is a JSON object")?;
    let name = o
        .get("name")
        .and_then(text)
        .ok_or("The preset has no name")?;
    let id = o
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| {
            format!(
                "preset.{}",
                file_name(&name.to_lowercase()).trim_end_matches(".json")
            )
        });
    let vendor = o
        .get("vendor")
        .and_then(text)
        .unwrap_or_else(|| "Generic".into());
    let fw = o.get("fw").and_then(|v| v.as_str()).unwrap_or("");
    let mut c = Map::new();
    let num = |k: &str| o.get(k).and_then(|v| v.as_f64());
    match fw {
        "grbl" | "fluidnc" | "grblhal" => {
            c.insert("firmware".into(), fw.into());
        }
        "ruida" => {
            // the VM answers Ruida over UDP next to its G-code controller
            c.insert("ruidaEnabled".into(), true.into());
            for k in ["ruidaPort", "ruidaJogPort"] {
                if let Some(v) = num(k) {
                    c.insert(k.into(), v.into());
                }
            }
            if let Some(m) = o
                .get("ruidaMagic")
                .and_then(|v| v.as_str())
                .and_then(|s| u8::from_str_radix(s, 16).ok())
            {
                c.insert("ruidaMagic".into(), m.into());
            }
            if let Some(org) = o.get("ruidaOrigin").and_then(|v| v.as_str()) {
                let camel = match org {
                    "top-right" => "topRight",
                    "top-left" => "topLeft",
                    "bottom-left" => "bottomLeft",
                    "bottom-right" => "bottomRight",
                    _ => "",
                };
                if !camel.is_empty() {
                    c.insert("ruidaOrigin".into(), camel.into());
                }
            }
        }
        other => {
            return Err(format!(
                "The virtual machine cannot answer like firmware \"{other}\" yet"
            ))
        }
    }
    for (from, to) in [
        ("bedW", "bedW"),
        ("bedH", "bedH"),
        ("sMax", "sMax"),
        ("rapid", "maxRate"),
        ("accel", "accel"),
        ("junction", "junctionDev"),
        ("rxBuffer", "rxBuffer"),
    ] {
        if let Some(v) = num(from) {
            c.insert(to.into(), v.into());
        }
    }
    if let Some(b) = num("baud") {
        c.insert("serialBaud".into(), (b as u32).into());
    }
    if let Some(p) = num("tcpPort") {
        c.insert("telnetEnabled".into(), true.into());
        c.insert("telnetPort".into(), p.into());
    }
    if let Some(p) = num("wsPort") {
        c.insert("wsEnabled".into(), true.into());
        c.insert("wsPort".into(), p.into());
    }
    match o.get("limitSwitches").and_then(|v| v.as_str()) {
        Some("yes") => {
            c.insert("homing".into(), true.into());
        }
        Some("no") => {
            c.insert("homing".into(), false.into());
        }
        _ => {}
    }
    let power = |l: Option<&Value>| l.and_then(|l| l.get("power")).and_then(|v| v.as_f64());
    if let Some(w) = power(o.get("laser")) {
        c.insert("laserWatts".into(), w.into());
    }
    let builtin = find(&id);
    let mut source = format!(
        "KizamuBeam device preset {id}: {}",
        o.get("source")
            .and_then(|v| v.as_str())
            .unwrap_or("no source given")
    );
    if let Some(b) = &builtin {
        source = format!("{} · {source}", b.source);
    }
    let make = |id: String, name: String, mut config: Map<String, Value>| {
        if let Some(b) = &builtin {
            for (k, v) in &b.config {
                config.insert(k.clone(), v.clone());
            }
        }
        Profile {
            id,
            vendor: vendor.clone(),
            name,
            verified: false,
            source: source.clone(),
            config,
        }
    };
    let variants = o.get("variants").and_then(|v| v.as_array());
    let out: Vec<Profile> = match variants {
        Some(vs) if !vs.is_empty() => vs
            .iter()
            .filter_map(|v| {
                let vid = v.get("id")?.as_str()?;
                let vname = v.get("name").and_then(text).unwrap_or_else(|| vid.into());
                let mut cv = c.clone();
                for k in ["bedW", "bedH"] {
                    if let Some(x) = v.get(k).and_then(|x| x.as_f64()) {
                        cv.insert(k.into(), x.into());
                    }
                }
                if let Some(w) = power(v.get("laser")) {
                    cv.insert("laserWatts".into(), w.into());
                }
                Some(make(format!("{id}/{vid}"), format!("{name} ({vname})"), cv))
            })
            .collect(),
        _ => vec![make(id.clone(), name.clone(), c)],
    };
    for p in &out {
        p.apply(&Config::default())?;
    }
    Ok(out)
}

impl Profile {
    /// Settings for this profile: the VM's defaults, the computer's own settings from `current`
    /// (ports, camera …), then the profile's values on top.
    pub fn apply(&self, current: &Config) -> Result<Config, String> {
        let mut v = serde_json::to_value(Config::default()).map_err(|e| e.to_string())?;
        let cur = serde_json::to_value(current).map_err(|e| e.to_string())?;
        let obj = v.as_object_mut().expect("Config is an object");
        for k in HOST_KEYS {
            if let Some(x) = cur.get(*k) {
                obj.insert((*k).into(), x.clone());
            }
        }
        for (k, x) in &self.config {
            if !obj.contains_key(k) {
                return Err(format!("profile {}: unknown setting {k}", self.id));
            }
            obj.insert(k.clone(), x.clone());
        }
        obj.insert("profile".into(), Value::String(self.id.clone()));
        let mut c: Config =
            serde_json::from_value(v).map_err(|e| format!("profile {}: {e}", self.id))?;
        c.sanitize();
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Firmware;

    #[test]
    fn builtin_profiles_are_valid_and_unique() {
        let all = builtin();
        assert_eq!(all[0].id, DEFAULT_PROFILE);
        for (i, p) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|q| q.id != p.id), "duplicate {}", p.id);
            assert!(!p.source.is_empty(), "{} names no source", p.id);
            p.apply(&Config::default()).unwrap();
        }
    }

    #[test]
    fn default_profile_is_the_default_config() {
        let c = find(DEFAULT_PROFILE)
            .unwrap()
            .apply(&Config::default())
            .unwrap();
        assert_eq!(c, Config::default());
    }

    #[test]
    fn applying_keeps_host_settings_and_resets_the_machine() {
        let cur = Config {
            telnet_port: 3333,
            camera_enabled: false,
            bed_w: 123.0,
            ..Config::default()
        };
        let c = find("generic.grbl").unwrap().apply(&cur).unwrap();
        assert_eq!(c.firmware, Firmware::Grbl);
        assert_eq!(c.profile, "generic.grbl");
        assert_eq!((c.telnet_port, c.camera_enabled), (3333, false));
        assert_eq!(c.bed_w, Config::default().bed_w);
    }

    #[test]
    fn unknown_keys_are_rejected() {
        let p = Profile {
            id: "x".into(),
            vendor: "x".into(),
            name: "x".into(),
            verified: false,
            source: "x".into(),
            config: serde_json::from_str(r#"{"bedWidth": 3}"#).unwrap(),
        };
        assert!(p.apply(&Config::default()).is_err());
    }

    #[test]
    fn preset_becomes_profiles_with_builtin_quirks() {
        let ray = r#"{"id":"snapmaker.ray","vendor":"Snapmaker","name":"Snapmaker Ray","fw":"grbl",
            "bedW":600,"bedH":400,"baud":460800,"tcpPort":23,"limitSwitches":"yes",
            "variants":[{"id":"20w","name":"20 W","laser":{"power":20}},{"id":"40w","name":"40 W","laser":{"power":40}}]}"#;
        let ps = from_preset(ray).unwrap();
        assert_eq!(ps.len(), 2);
        assert_eq!(ps[1].id, "snapmaker.ray/40w");
        assert_eq!(ps[1].name, "Snapmaker Ray (40 W)");
        let c = ps[1].apply(&Config::default()).unwrap();
        // from the built-in profile: Grbl_Esp32 and its quirks, not plain GRBL
        assert_eq!(c.firmware, Firmware::GrblEsp32);
        assert!(c.motors_off_resets_position);
        assert_eq!(
            (c.bed_w, c.serial_baud, c.telnet_port),
            (600.0, 460_800, 23)
        );
        assert_eq!(c.laser_watts, 40.0, "the variant's laser power");
    }

    #[test]
    fn generic_and_ruida_presets_import() {
        let g = r#"{"id":"ortur.lm3","vendor":"Ortur","name":{"de":"Laser Master 3","en":"Laser Master 3"},
            "fw":"grbl","bedW":400,"bedH":380,"baud":115200,"laser":{"power":10}}"#;
        let c = from_preset(g).unwrap()[0]
            .apply(&Config::default())
            .unwrap();
        assert_eq!(
            (c.firmware, c.bed_h, c.laser_watts),
            (Firmware::Grbl, 380.0, 10.0)
        );
        let r = r#"{"id":"generic.ruida","name":"Ruida","fw":"ruida","bedW":600,"bedH":400,
            "ruidaOrigin":"top-left","ruidaMagic":"11"}"#;
        let c = from_preset(r).unwrap()[0]
            .apply(&Config::default())
            .unwrap();
        assert!(c.ruida_enabled);
        assert_eq!(c.ruida_magic, 0x11);
        assert_eq!(c.ruida_origin, crate::config::RuidaOrigin::TopLeft);
        assert!(from_preset(r#"{"name":"x","fw":"marlin","bedW":1,"bedH":1}"#).is_err());
    }

    #[test]
    fn imported_profiles_are_listed_and_replace_builtin_ones() {
        let dir = std::env::temp_dir().join(format!("kzb-vm-profiles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = find("generic.grbl").unwrap();
        p.name = "Mine".into();
        std::fs::write(
            dir.join(file_name(&p.id)),
            serde_json::to_string(&p).unwrap(),
        )
        .unwrap();
        std::fs::write(dir.join("broken.json"), "{").unwrap();
        let list = all(Some(&dir));
        assert_eq!(list.len(), builtin().len());
        assert_eq!(
            list.iter().find(|q| q.id == "generic.grbl").unwrap().name,
            "Mine"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_config_with_flavor_still_loads() {
        let c: Config = serde_json::from_str(r#"{"flavor":"grbl","bedW":300}"#).unwrap();
        assert_eq!(c.firmware, Firmware::Grbl);
        assert_eq!(c.profile, DEFAULT_PROFILE);
    }
}
