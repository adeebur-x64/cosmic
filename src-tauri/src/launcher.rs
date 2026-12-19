use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
pub struct AppEntry {
    pub name: String,
    pub app_id: String,
    pub category: String,
}

static ICON_CACHE: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

#[cfg(target_os = "windows")]
fn classify_app(name: &str, app_id: &str) -> &'static str {
    let n = name.to_lowercase();
    let id = app_id.to_lowercase();

    let is_system_id = id.starts_with("windows.immersivecontrolpanel")
        || id.starts_with("microsoft.windows.")
        || id.starts_with("microsoftwindows.")
        || id.starts_with("microsoft.windowsstore")
        || id.starts_with("microsoft.windowscalculator")
        || id.starts_with("microsoft.windowscamera")
        || id.starts_with("microsoft.windowsalarms")
        || id.starts_with("microsoft.windowsterminal")
        || id.starts_with("microsoft.windowssoundrecorder")
        || id.starts_with("microsoft.screensketch")
        || id.starts_with("microsoft.paint")
        || id.starts_with("microsoft.mspaint")
        || id.starts_with("microsoft.getstarted")
        || id.starts_with("microsoft.gethelp")
        || id.ends_with(".msc")
        || id.contains("\\system32\\")
        || id.contains("\\syswow64\\")
        || id.contains("1ac14e77-02e7-4e5d-b744-2eb1ae5198b7");

    let is_system_name = matches!(
        n.as_str(),
        "settings"
            | "control panel"
            | "task manager"
            | "file explorer"
            | "this pc"
            | "command prompt"
            | "run"
            | "windows powershell"
            | "windows powershell (x86)"
            | "windows powershell ise"
            | "windows powershell ise (x86)"
            | "windows security"
            | "registry editor"
            | "services"
            | "device manager"
            | "disk cleanup"
            | "resource monitor"
            | "performance monitor"
            | "event viewer"
            | "system configuration"
            | "system information"
            | "computer management"
            | "task scheduler"
            | "windows defender firewall with advanced security"
            | "defragment and optimize drives"
            | "windows memory diagnostic"
            | "remote desktop connection"
            | "character map"
            | "magnifier"
            | "narrator"
            | "on-screen keyboard"
            | "snipping tool"
            | "snip & sketch"
            | "steps recorder"
            | "windows backup"
            | "windows administrative tools"
            | "windows fax and scan"
            | "windows speech recognition"
            | "odbc data sources (32-bit)"
            | "odbc data sources (64-bit)"
            | "recovery drive"
            | "component services"
            | "iscsi initiator"
    );

    if is_system_id || is_system_name {
        "system"
    } else {
        "app"
    }
}

#[cfg(target_os = "windows")]
fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    let mut i = 0;
    while i < data.len() {
        let b0 = data[i] as u32;
        let b1 = if i + 1 < data.len() { data[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < data.len() { data[i + 2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if i + 1 < data.len() {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < data.len() {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

#[cfg(target_os = "windows")]
unsafe fn hbitmap_to_bmp_data_url(hbm: windows::Win32::Graphics::Gdi::HBITMAP) -> Option<String> {
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, DIB_RGB_COLORS,
    };

    let mut bm = BITMAP::default();
    if GetObjectW(
        hbm,
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bm as *mut _ as *mut _),
    ) == 0
    {
        return None;
    }

    let width = bm.bmWidth;
    let height = bm.bmHeight.abs();
    if width <= 0 || height <= 0 || width > 256 || height > 256 {
        return None;
    }
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let pixel_bytes_len = (width as usize) * (height as usize) * 4;
    let mut pixels = vec![0u8; pixel_bytes_len];

    let hdc = CreateCompatibleDC(None);
    if hdc.0 == 0 {
        return None;
    }
    let copied = GetDIBits(
        hdc,
        hbm,
        0,
        height as u32,
        Some(pixels.as_mut_ptr() as *mut _),
        &mut bi,
        DIB_RGB_COLORS,
    );
    let _ = DeleteDC(hdc);

    if copied == 0 {
        return None;
    }
    let has_alpha = pixels.chunks_exact(4).any(|p| p[3] != 0);
    if !has_alpha {
        let has_color = pixels.chunks_exact(4).any(|p| p[0] != 0 || p[1] != 0 || p[2] != 0);
        if !has_color {
            return None;
        }
        for p in pixels.chunks_exact_mut(4) {
            p[3] = 255;
        }
    }
    const FILE_HEADER_SIZE: u32 = 14;
    const V4_HEADER_SIZE: u32 = 108;
    let pixel_offset = FILE_HEADER_SIZE + V4_HEADER_SIZE;
    let total_size = pixel_offset + (pixels.len() as u32);

    let mut bmp = Vec::with_capacity(total_size as usize);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&total_size.to_le_bytes());
    bmp.extend_from_slice(&0u16.to_le_bytes()); 
    bmp.extend_from_slice(&0u16.to_le_bytes());
    bmp.extend_from_slice(&pixel_offset.to_le_bytes());

    bmp.extend_from_slice(&V4_HEADER_SIZE.to_le_bytes()); 
    bmp.extend_from_slice(&width.to_le_bytes()); 
    bmp.extend_from_slice(&height.to_le_bytes()); 
    bmp.extend_from_slice(&1u16.to_le_bytes()); 
    bmp.extend_from_slice(&32u16.to_le_bytes()); 
    bmp.extend_from_slice(&3u32.to_le_bytes()); 
    bmp.extend_from_slice(&(pixels.len() as u32).to_le_bytes()); 
    bmp.extend_from_slice(&0i32.to_le_bytes()); 
    bmp.extend_from_slice(&0i32.to_le_bytes()); 
    bmp.extend_from_slice(&0u32.to_le_bytes()); 
    bmp.extend_from_slice(&0u32.to_le_bytes()); 
    bmp.extend_from_slice(&0x00FF0000u32.to_le_bytes()); 
    bmp.extend_from_slice(&0x0000FF00u32.to_le_bytes()); 
    bmp.extend_from_slice(&0x000000FFu32.to_le_bytes()); 
    bmp.extend_from_slice(&0xFF000000u32.to_le_bytes()); 
    bmp.extend_from_slice(&0x73524742u32.to_le_bytes()); 
    bmp.extend_from_slice(&[0u8; 36]); 
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes()); 
    bmp.extend_from_slice(&0u32.to_le_bytes()); 

    bmp.extend_from_slice(&pixels);

    Some(format!("data:image/bmp;base64,{}", base64_encode(&bmp)))
}

#[cfg(target_os = "windows")]
unsafe fn pwstr_to_string(ptr: windows::core::PWSTR) -> Option<String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    if ptr.is_null() {
        return None;
    }
    let s = ptr.to_string().ok();
    CoTaskMemFree(Some(ptr.0 as *const _));
    s
}

#[cfg(target_os = "windows")]
fn get_installed_apps_native() -> Vec<AppEntry> {
    use windows::Win32::{
        System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED},
        UI::Shell::{
            BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem,
            SHGetKnownFolderItem, KF_FLAG_DEFAULT, SIGDN_NORMALDISPLAY,
            SIGDN_PARENTRELATIVEPARSING,
        },
    };

    let mut apps: Vec<AppEntry> = Vec::new();
    let mut seen_ids: std::collections::HashSet<String> = std::collections::HashSet::new();

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let folder: IShellItem =
            match SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) {
                Ok(item) => item,
                Err(_) => return apps,
            };

        let enumerator: IEnumShellItems = match folder.BindToHandler(None, &BHID_EnumItems) {
            Ok(e) => e,
            Err(_) => return apps,
        };

        let mut buffer: [Option<IShellItem>; 32] = Default::default();
        loop {
            let mut fetched = 0u32;
            let _ = enumerator.Next(&mut buffer, Some(&mut fetched));
            if fetched == 0 {
                break;
            }

            for slot in buffer.iter_mut().take(fetched as usize) {
                if let Some(item) = slot.take() {
                    let name = item
                        .GetDisplayName(SIGDN_NORMALDISPLAY)
                        .ok()
                        .and_then(|p| pwstr_to_string(p));
                    let app_id = item
                        .GetDisplayName(SIGDN_PARENTRELATIVEPARSING)
                        .ok()
                        .and_then(|p| pwstr_to_string(p));

                    if let (Some(raw_name), Some(raw_id)) = (name, app_id) {
                        let clean_name = raw_name.trim().to_string();
                        let clean_id = raw_id.trim().to_string();
                        if clean_name.is_empty() || clean_id.is_empty() {
                            continue;
                        }
                        if seen_ids.insert(clean_id.clone()) {
                            let category = classify_app(&clean_name, &clean_id).to_string();
                            apps.push(AppEntry {
                                name: clean_name,
                                app_id: clean_id,
                                category,
                            });
                        }
                    }
                }
            }
        }
    }

    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

#[cfg(target_os = "windows")]
fn get_app_icons_native(app_ids: Vec<String>) -> HashMap<String, Option<String>> {
    use windows::core::{ComInterface, HSTRING};
    use windows::Win32::{
        Foundation::SIZE,
        Graphics::Gdi::DeleteObject,
        System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED},
        UI::Shell::{
            IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
            SIIGBF_ICONONLY,
        },
    };

    let mut result = HashMap::with_capacity(app_ids.len());
    let mut missing = Vec::new();

    if let Ok(guard) = ICON_CACHE.lock() {
        if let Some(cache) = guard.as_ref() {
            for id in app_ids {
                if let Some(cached) = cache.get(&id) {
                    result.insert(id, cached.clone());
                } else {
                    missing.push(id);
                }
            }
        } else {
            missing = app_ids;
        }
    } else {
        missing = app_ids;
    }

    if missing.is_empty() {
        return result;
    }

    let mut newly_loaded: HashMap<String, Option<String>> = HashMap::with_capacity(missing.len());

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        for id in missing {
            let parsing_path = HSTRING::from(format!("shell:AppsFolder\\{}", id));
            let icon = SHCreateItemFromParsingName::<_, _, IShellItem>(&parsing_path, None)
                .ok()
                .and_then(|item| item.cast::<IShellItemImageFactory>().ok())
                .and_then(|factory| {
                    let hbm = factory
                        .GetImage(
                            SIZE { cx: 48, cy: 48 },
                            SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
                        )
                        .ok()?;
                    let encoded = hbitmap_to_bmp_data_url(hbm);
                    let _ = DeleteObject(hbm);
                    encoded
                });

            newly_loaded.insert(id, icon);
        }
    }

    if let Ok(mut guard) = ICON_CACHE.lock() {
        let cache = guard.get_or_insert_with(HashMap::new);
        for (id, icon) in &newly_loaded {
            cache.insert(id.clone(), icon.clone());
        }
    }

    for (id, icon) in newly_loaded {
        result.insert(id, icon);
    }

    result
}

#[cfg(target_os = "windows")]
fn launch_app_native(app_id: &str) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::{
        Foundation::HWND,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };

    let target = HSTRING::from(format!("shell:AppsFolder\\{}", app_id));
    let verb = windows::core::w!("open");

    let res = unsafe { ShellExecuteW(HWND(0), verb, &target, None, None, SW_SHOWNORMAL) };
    if res.0 <= 32 {
        Err(format!("ShellExecuteW failed with code {}", res.0))
    } else {
        Ok(())
    }
}

#[tauri::command]
pub async fn get_installed_apps() -> Vec<AppEntry> {
    #[cfg(target_os = "windows")]
    {
        return tauri::async_runtime::spawn_blocking(get_installed_apps_native)
            .await
            .unwrap_or_default();
    }

    #[cfg(not(target_os = "windows"))]
    Vec::new()
}

#[tauri::command]
pub async fn get_app_icons(app_ids: Vec<String>) -> HashMap<String, Option<String>> {
    #[cfg(target_os = "windows")]
    {
        return tauri::async_runtime::spawn_blocking(move || get_app_icons_native(app_ids))
            .await
            .unwrap_or_default();
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = app_ids;
        HashMap::new()
    }
}

#[tauri::command]
pub fn launch_app(app_id: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    return launch_app_native(&app_id);

    #[cfg(not(target_os = "windows"))]
    {
        let _ = app_id;
        Err("Not supported on this OS".into())
    }
}
