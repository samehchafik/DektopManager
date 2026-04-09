// Prevents additional console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WebviewWindow,
};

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

    // Returns the 1-based index of the current space among user spaces
    pub fn current_space_index() -> u32 {
        unsafe {
            let cid = CGSMainConnectionID();
            let active = CGSGetActiveSpace(cid);
            let spaces_ref = CGSCopyManagedDisplaySpaces(cid);
            if spaces_ref.is_null() {
                return 1;
            }
            // CGSCopyManagedDisplaySpaces returns a CFArray of dicts
            use core_foundation::array::CFArray;
            use core_foundation::base::{CFType, TCFType};
            use core_foundation::dictionary::CFDictionary;
            use core_foundation::number::CFNumber;
            use core_foundation::string::CFString;

            let displays: CFArray<CFDictionary<CFString, CFType>> =
                CFArray::wrap_under_create_rule(spaces_ref as *mut _);

            let spaces_key = CFString::new("Spaces");
            let id_key = CFString::new("id64");

            let mut index: u32 = 1;
            let mut count: u32 = 0;

            for i in 0..displays.len() {
                let display = displays.get(i).unwrap();
                if let Some(spaces_val) = display.find(&spaces_key) {
                    let spaces_arr: CFArray<CFDictionary<CFString, CFType>> =
                        CFArray::wrap_under_get_rule(spaces_val.as_CFTypeRef() as *mut _);
                    for j in 0..spaces_arr.len() {
                        count += 1;
                        if let Some(space_dict) = spaces_arr.get(j) {
                            if let Some(id_val) = space_dict.find(&id_key) {
                                let num: CFNumber =
                                    CFNumber::wrap_under_get_rule(id_val.as_CFTypeRef() as *mut _);
                                if let Some(id) = num.to_i64() {
                                    if id as u64 == active {
                                        index = count;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            index
        }
    }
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

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_current_space])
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
