const COMMANDS: &[&str] = &[
    "get_bootstrap",
    "update_settings",
    "validate_shortcut",
    "player_command",
    "toggle_favorite",
    "play_track",
    "play_playlist",
    "play_favorites",
    "clear_queue",
    "ytm_show",
    "ytm_search",
    "ytm_reload",
    "ytm_confirm_still_there",
    "ytm_report",
    "overlay_toggle",
    "overlay_set_visible",
    "overlay_set_position",
    "overlay_move",
    "list_favorites",
    "set_track_favorite",
    "remove_favorite",
    "list_playlists",
    "create_playlist",
    "rename_playlist",
    "delete_playlist",
    "get_playlist_tracks",
    "add_to_playlist",
    "add_current_to_playlist",
    "remove_from_playlist",
    "move_playlist_entry",
    "list_history",
    "clear_history",
    "get_stats",
    "clear_stats",
    "main_minimize",
    "quit_app",
    "restart_app",
    "open_spotify",
    "update_state",
    "update_check",
    "update_install_now",
    "ytm_lyrics",
    "get_lyrics",
    "import_ytm_playlist",
    "ytm_import",
];

fn main() {
    // Every app command gets its own permission so each window (and the
    // remote YouTube Music page in particular) only gets what it needs.
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run tauri-build");
}
