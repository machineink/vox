//! Build script: generates Tauri's context and the permission files for the launcher's own
//! commands, so each command needs an `allow-*` entry in a capability to be callable.

fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "launcher_info",
            "check_update",
            "install_update",
            "versions_state",
            "install_channel",
            "start_game",
            "game_log_tail",
            "support_pending",
            "support_preview",
            "support_save",
            "support_open_folder",
            "support_dismiss",
            "support_send",
            "open_report",
            "list_profiles",
            "save_profile",
            "delete_profile",
            "select_profile",
            "get_game_settings",
            "save_game_settings",
            "get_avatar_settings",
            "save_avatar_settings",
            "avatar_state",
            "install_avatar",
            "start_avatar",
            "list_packs",
            "add_pack",
            "remove_pack",
            "account_state",
            "sign_in",
            "cancel_sign_in",
            "sign_out",
            "support_pending",
            "support_preview",
            "support_save",
            "support_open_folder",
            "support_dismiss",
            "support_send",
            "dismiss_not_moved",
        ]),
    ))
    .expect("tauri build script failed");
}
