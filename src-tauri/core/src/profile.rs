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
];

/// Profiles shipped with the VM, the default first
pub fn builtin() -> Vec<Profile> {
    BUILTIN
        .iter()
        .map(|s| serde_json::from_str(s).expect("built-in profile is valid JSON"))
        .collect()
}

pub fn find(id: &str) -> Option<Profile> {
    builtin().into_iter().find(|p| p.id == id)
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
    fn old_config_with_flavor_still_loads() {
        let c: Config = serde_json::from_str(r#"{"flavor":"grbl","bedW":300}"#).unwrap();
        assert_eq!(c.firmware, Firmware::Grbl);
        assert_eq!(c.profile, DEFAULT_PROFILE);
    }
}
