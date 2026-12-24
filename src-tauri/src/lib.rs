mod calibrator;
mod catalog;
mod commands;
mod downloads;
mod engines;
mod extract;
mod game;
mod http;
mod lobby;
mod modpack;
mod session;
mod shop;
mod skins;
mod songs;
mod state;


use std::time::Duration;
use tauri::Manager;

/// Папка данных. Если лаунчер раньше работал на Electron — продолжаем использовать его папку данных,
/// чтобы сборки, статистика, музыка и песни остались на месте.
fn resolve_data_dir(app: &tauri::AppHandle) -> std::path::PathBuf {
    if let Ok(cfg) = app.path().config_dir() {
        let old = cfg.join("cfd-fnf-launcher").join("data");
        if old.join("state.json").exists() {
            return old;
        }
    }
    app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("cfd-fnf-launcher")).join("data")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut b = tauri::Builder::default();
    #[cfg(desktop)]
    {
        // второй запуск не нужен: он испортил бы состояние
        b = b.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }));
    }
    b.plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let data = resolve_data_dir(&handle);
            std::fs::create_dir_all(&data).ok();
            let downloads = downloads::Downloads::new(handle.clone());
            let lobby = lobby::LobbyHandle::new(handle.clone());
            app.manage(state::AppState::new(data, downloads, lobby));
            game::spawn_live_relay(handle.clone());
            let h = handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(5)).await;
                game::check_engine_updates(h).await;
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::state_get,
            commands::settings_set,
            commands::instance_create,
            commands::instance_delete,
            commands::gb_browse,
            commands::gb_details,
            commands::gb_install,
            commands::engine_versions,
            commands::mod_flag,
            commands::mod_remove,
            commands::open_folder,
            commands::mod_sizes,
            commands::inst_sizes,
            commands::mods_rescan,
            commands::local_import,
            commands::dl_list,
            commands::dl_act,
            commands::game_play,
            commands::game_play_opponent,
            commands::log_get,
            commands::inst_keys,
            commands::keys_apply_all,
            commands::music_add,
            commands::music_url,
            commands::music_buy,
            commands::music_remove,
            commands::open_url,
            commands::wallpaper_set,
            commands::wallpaper_clear,
            commands::wallpaper_path,
            commands::games_dir_set,
            commands::skins_list,
            commands::skins_set,
            calibrator::calibrator_skins,
            calibrator::calibrator_skin,
            calibrator::calibrator_load,
            calibrator::calibrator_save,
            commands::song_list,
            commands::song_create,
            commands::song_get,
            commands::song_save,
            commands::song_delete,
            commands::song_audio,
            commands::song_url,
            commands::song_export,
            commands::lobby_host,
            commands::lobby_join,
            commands::lobby_ready,
            commands::lobby_start,
            commands::lobby_leave,
            commands::lobby_sync,
            commands::lobby_songs,
            commands::lobby_config,
            commands::lobby_round_reset,
            commands::shop_catalog,
            commands::shop_open,
            commands::shop_buy,
            commands::win,
        ])
        .run(tauri::generate_context!())
        .expect("ошибка запуска приложения");
}
