//! KizamuBeam Virtual Machine: window for the virtual laser machine. The controller itself lives in
//! `kizamubeam-vm-core`; this file stores the settings and hands state, console traffic and
//! travelled segments to the UI.

use kizamubeam_vm_core::{
    net::ClientInfo, net::ServerInfo, profile, Config, Event, Profile, Runner, Snapshot,
};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::State;

pub struct Vm(pub Mutex<Runner>);

/// Saved settings (own folder, independent of KizamuBeam)
pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("org.kizamubeam.vm").join("config.json"))
}

/// Profiles imported from device presets, one JSON file each
pub fn profiles_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("org.kizamubeam.vm").join("profiles"))
}

pub fn load_config() -> Config {
    let mut c = config_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<Config>(&s).ok())
        .unwrap_or_default();
    c.sanitize();
    c
}

pub fn save_config(c: &Config) -> Result<(), String> {
    let p = config_path().ok_or("Kein Ordner für Einstellungen")?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, serde_json::to_string_pretty(c).unwrap()).map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Poll {
    snapshot: Snapshot,
    events: Vec<Event>,
    /// 7 numbers per segment: x0, y0, x1, y1, power 0…1, duration s, rapid 0/1
    segments: Vec<f32>,
    clients: Vec<ClientInfo>,
    /// someone watches the camera: the window should render images
    camera_wanted: bool,
    camera_viewers: usize,
}

#[tauri::command]
fn vm_poll(vm: State<'_, Vm>) -> Poll {
    let r = vm.0.lock().unwrap();
    let events = r.take_events();
    if events.iter().any(|e| matches!(e, Event::ConfigChanged)) {
        let _ = save_config(&r.config());
    }
    let mut segments = Vec::new();
    for s in r.take_segments() {
        segments.extend_from_slice(&[
            s.x0,
            s.y0,
            s.x1,
            s.y1,
            s.power,
            s.dur,
            if s.rapid { 1.0 } else { 0.0 },
        ]);
    }
    let cam = r.camera();
    Poll {
        snapshot: r.snapshot(),
        events,
        segments,
        clients: r.clients(),
        camera_wanted: cam.wanted(),
        camera_viewers: cam.viewers(),
    }
}

/// Camera image from the window (JPEG as raw body)
#[tauri::command]
fn vm_camera_frame(vm: State<'_, Vm>, request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(jpeg) = request.body() else {
        return Err("JPEG erwartet".into());
    };
    let cam = vm.0.lock().unwrap().camera();
    cam.push(jpeg.clone());
    Ok(())
}

#[tauri::command]
fn vm_config(vm: State<'_, Vm>) -> Config {
    vm.0.lock().unwrap().config()
}

#[tauri::command]
fn vm_set_config(vm: State<'_, Vm>, config: Config) -> Result<ServerInfo, String> {
    let mut r = vm.0.lock().unwrap();
    r.set_config(config);
    save_config(&r.config())?;
    Ok(r.info())
}

/// Machine profiles to choose from
#[tauri::command]
fn vm_profiles() -> Vec<Profile> {
    profile::all(profiles_dir().as_deref())
}

/// Take over a KizamuBeam device preset (JSON text) as profiles, one per variant
#[tauri::command]
fn vm_import_preset(json: String) -> Result<Vec<Profile>, String> {
    let list = profile::from_preset(&json)?;
    let dir = profiles_dir().ok_or("Kein Ordner für Einstellungen")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for p in &list {
        let text = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(profile::file_name(&p.id)), text).map_err(|e| e.to_string())?;
    }
    Ok(list)
}

/// Settings `config` would have with profile `id` (not applied yet: the settings dialog saves them)
#[tauri::command]
fn vm_profile_config(id: String, config: Config) -> Result<Config, String> {
    profile::all(profiles_dir().as_deref())
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("Unbekanntes Profil {id}"))?
        .apply(&config)
}

#[tauri::command]
fn vm_server_info(vm: State<'_, Vm>) -> ServerInfo {
    vm.0.lock().unwrap().info()
}

#[tauri::command]
fn vm_restart_servers(vm: State<'_, Vm>) -> ServerInfo {
    let mut r = vm.0.lock().unwrap();
    r.restart_servers();
    r.info()
}

/// Line from the window's console
#[tauri::command]
fn vm_send(vm: State<'_, Vm>, line: String) {
    vm.0.lock()
        .unwrap()
        .send_local(format!("{}\n", line.trim_end()).as_bytes());
}

#[tauri::command]
fn vm_realtime(vm: State<'_, Vm>, byte: u8) {
    vm.0.lock().unwrap().send_local(&[byte]);
}

#[tauri::command]
fn vm_power_cycle(vm: State<'_, Vm>) {
    vm.0.lock().unwrap().power_cycle();
}

#[tauri::command]
fn vm_lan_addresses() -> Vec<String> {
    // own network address: "connect" a UDP socket (sends nothing) and read its local address
    let mut out = Vec::new();
    if let Ok(s) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if s.connect("192.0.2.1:9").is_ok() {
            if let Ok(a) = s.local_addr() {
                out.push(a.ip().to_string());
            }
        }
    }
    out
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let runner = Runner::start(load_config());
    tauri::Builder::default()
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .manage(Vm(Mutex::new(runner)))
        .invoke_handler(tauri::generate_handler![
            vm_poll,
            vm_camera_frame,
            vm_config,
            vm_set_config,
            vm_profiles,
            vm_profile_config,
            vm_import_preset,
            vm_server_info,
            vm_restart_servers,
            vm_send,
            vm_realtime,
            vm_power_cycle,
            vm_lan_addresses
        ])
        .run(tauri::generate_context!())
        .expect("KizamuBeam Virtual Machine konnte nicht starten");
}
