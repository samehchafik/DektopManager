// Prevents additional console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WebviewWindow,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

// ─── Spaces module (macOS only) ───────────────────────────────────────────────

#[cfg(target_os = "macos")]
mod spaces {
    use std::ffi::c_void;

    #[repr(C)]
    struct __CGSConnection {
        _priv: u8,
    }
    type CGSConnectionID = *mut __CGSConnection;
    type CGSSpaceID = u64;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGSMainConnectionID() -> CGSConnectionID;
        fn CGSGetActiveSpace(cid: CGSConnectionID) -> CGSSpaceID;
        fn CGSCopyManagedDisplaySpaces(cid: CGSConnectionID) -> *mut c_void;
    }

    pub struct SpaceInfo {
        pub active_id: u64,
        pub active_index: u32,
        pub all_space_ids: Vec<u64>,
    }

    /// Returns detailed info about all spaces and the active one.
    pub fn get_space_info() -> SpaceInfo {
        unsafe {
            let cid = CGSMainConnectionID();
            let active = CGSGetActiveSpace(cid);
            let spaces_ref = CGSCopyManagedDisplaySpaces(cid);

            if spaces_ref.is_null() {
                return SpaceInfo {
                    active_id: 0,
                    active_index: 1,
                    all_space_ids: vec![],
                };
            }

            use core_foundation::array::CFArray;
            use core_foundation::base::{CFType, TCFType};
            use core_foundation::dictionary::CFDictionary;
            use core_foundation::number::CFNumber;
            use core_foundation::string::CFString;

            let displays: CFArray<CFDictionary<CFString, CFType>> =
                CFArray::wrap_under_create_rule(spaces_ref as *mut _);

            let spaces_key = CFString::new("Spaces");
            let id_key = CFString::new("id64");
            let type_key = CFString::new("type");

            let mut all_ids: Vec<u64> = Vec::new();
            let mut active_index: u32 = 1;

            for i in 0..displays.len() {
                let display = displays.get(i).unwrap();
                if let Some(spaces_val) = display.find(&spaces_key) {
                    let spaces_arr: CFArray<CFDictionary<CFString, CFType>> =
                        CFArray::wrap_under_get_rule(spaces_val.as_CFTypeRef() as *mut _);
                    for j in 0..spaces_arr.len() {
                        if let Some(space_dict) = spaces_arr.get(j) {
                            // Filter: only type 0 = regular user desktop
                            // type 4 = fullscreen app space
                            let is_user_space = space_dict
                                .find(&type_key)
                                .and_then(|t| {
                                    let n: CFNumber =
                                        CFNumber::wrap_under_get_rule(t.as_CFTypeRef() as *mut _);
                                    n.to_i32()
                                })
                                .map(|t| t == 0)
                                .unwrap_or(false);

                            if !is_user_space {
                                continue;
                            }

                            if let Some(id_val) = space_dict.find(&id_key) {
                                let num: CFNumber =
                                    CFNumber::wrap_under_get_rule(id_val.as_CFTypeRef() as *mut _);
                                if let Some(id) = num.to_i64() {
                                    let id = id as u64;
                                    all_ids.push(id);
                                    if id == active {
                                        active_index = all_ids.len() as u32;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            SpaceInfo {
                active_id: active,
                active_index,
                all_space_ids: all_ids,
            }
        }
    }

    /// Returns the 1-based index of the current space (backward compat).
    pub fn current_space_index() -> u32 {
        get_space_info().active_index
    }
}

// ─── Config module ────────────────────────────────────────────────────────────

mod config {
    use serde::{Deserialize, Serialize};
    use std::collections::HashMap;
    use std::fs;
    use std::path::PathBuf;

    #[derive(Serialize, Deserialize, Default, Clone)]
    pub struct Config {
        #[serde(default)]
        pub space_names: HashMap<String, String>,
    }

    pub fn config_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        let dir = PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("com.sameh.deskmanager");
        dir.join("config.json")
    }

    pub fn load_config() -> Config {
        let path = config_path();
        match fs::read_to_string(&path) {
            Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
            Err(_) => Config::default(),
        }
    }

    pub fn save_config(config: &Config) -> Result<(), String> {
        let path = config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
        fs::write(&path, json).map_err(|e| e.to_string())
    }

    /// Remove entries for space IDs that no longer exist.
    pub fn cleanup_orphans(config: &mut Config, current_ids: &[u64]) {
        let valid: std::collections::HashSet<String> =
            current_ids.iter().map(|id| id.to_string()).collect();
        config.space_names.retain(|k, _| valid.contains(k));
    }
}

// ─── Tauri commands ───────────────────────────────────────────────────────────

#[derive(Serialize)]
struct SpaceResponse {
    index: u32,
    total: u32,
    name: Option<String>,
    space_id: String,
}

#[tauri::command]
fn get_current_space() -> u32 {
    #[cfg(target_os = "macos")]
    {
        spaces::current_space_index()
    }
    #[cfg(not(target_os = "macos"))]
    {
        1
    }
}

#[tauri::command]
fn get_space_with_name() -> SpaceResponse {
    #[cfg(target_os = "macos")]
    {
        let info = spaces::get_space_info();
        let mut cfg = config::load_config();

        // Cleanup orphaned entries
        config::cleanup_orphans(&mut cfg, &info.all_space_ids);
        let _ = config::save_config(&cfg);

        let id_str = info.active_id.to_string();
        let name = cfg.space_names.get(&id_str).cloned();

        SpaceResponse {
            index: info.active_index,
            total: info.all_space_ids.len() as u32,
            name,
            space_id: id_str,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        SpaceResponse {
            index: 1,
            total: 1,
            name: None,
            space_id: "0".to_string(),
        }
    }
}

#[tauri::command]
fn set_space_name(space_id: String, name: String) -> Result<(), String> {
    let mut cfg = config::load_config();
    let trimmed = name.trim().to_string();
    if trimmed.is_empty() {
        cfg.space_names.remove(&space_id);
    } else {
        cfg.space_names.insert(space_id, trimmed);
    }
    config::save_config(&cfg)
}

/// Switch space by simulating Ctrl+Arrow via osascript.
#[tauri::command]
fn switch_space(direction: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        // Left arrow = 123, Right arrow = 124
        let key_code = match direction.as_str() {
            "left" => 123,
            "right" => 124,
            _ => return Err("Invalid direction".to_string()),
        };

        let script = format!(
            "tell application \"System Events\" to key code {} using control down",
            key_code
        );

        std::process::Command::new("osascript")
            .arg("-e")
            .arg(&script)
            .output()
            .map_err(|e| e.to_string())?;

        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = direction;
        Err("Not supported on this platform".to_string())
    }
}

// ─── macOS window behavior ───────────────────────────────────────────────────

#[cfg(target_os = "macos")]
fn setup_window_behavior(window: &WebviewWindow) {
    use objc::runtime::Object;
    use objc::{msg_send, sel, sel_impl};

    let ns_window: *mut Object = window.ns_window().unwrap() as *mut Object;
    unsafe {
        // NSWindowCollectionBehaviorCanJoinAllSpaces = 1 << 0
        // NSWindowCollectionBehaviorStationary = 1 << 4
        // NSWindowCollectionBehaviorIgnoresCycle = 1 << 6
        let behavior: u64 = (1 << 0) | (1 << 4) | (1 << 6);
        let _: () = msg_send![ns_window, setCollectionBehavior: behavior];
        // kCGFloatingWindowLevel = 3
        let _: () = msg_send![ns_window, setLevel: 3i64];
    }
}

// ─── Main ─────────────────────────────────────────────────────────────────────

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            get_current_space,
            get_space_with_name,
            set_space_name,
            switch_space,
        ])
        .setup(|app| {
            let window = app.get_webview_window("main").unwrap();

            #[cfg(target_os = "macos")]
            {
                setup_window_behavior(&window);
                // Hide dock icon
                use tauri::ActivationPolicy;
                app.set_activation_policy(ActivationPolicy::Accessory);
            }

            // Build tray menu
            let show_item = MenuItem::with_id(app, "show", "Afficher", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let _tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("main") {
                            if w.is_visible().unwrap_or(false) {
                                let _ = w.hide();
                            } else {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                    }
                })
                .build(app)?;

            // Global shortcut: Cmd+Ctrl+B to show/wake the window
            let shortcut: Shortcut = "Super+Ctrl+B".parse().unwrap();
            let app_handle = app.handle().clone();
            app.global_shortcut().on_shortcut(shortcut, move |_app, _shortcut, _event| {
                if let Some(w) = app_handle.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            })?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
