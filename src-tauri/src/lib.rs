#[cfg(all(feature = "simulated-machine", not(debug_assertions)))]
compile_error!("the simulated machine must never be built into a release; build it with --debug");

use tauri::Manager;

mod app;
mod bar_settings;
mod bar_settings_commands;
mod config;
mod deployment;
mod deployment_workflow;
mod devices;
mod error;
mod external_boot;
mod firmware;
mod hardware_support;
#[cfg(target_os = "linux")]
mod linux;
mod machine;
mod nvidia_profiles;
mod path_chooser;
mod reboot;
mod resizable_bar;
mod resizable_bar_commands;
mod settings_snapshot;
#[cfg(feature = "simulated-machine")]
mod simulated_machine;
mod status;

pub fn run() {
    // First of all, while the program has one thread: on Linux the first call sets an
    // environment variable and the second may start the program again (see the functions).
    #[cfg(target_os = "linux")]
    {
        linux::desktop::avoid_nvidia_rendering_faults();
        linux::desktop::prefer_desktop_file_chooser();
    }
    #[cfg_attr(not(feature = "simulated-machine"), allow(unused_mut))]
    let mut context = tauri::generate_context!();
    #[cfg(feature = "simulated-machine")]
    simulated_machine::open_devtools_port(&mut context);
    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    // The window opens where and as large as it was left. The simulated machine always starts
    // from the configured size, so its screenshots do not depend on an earlier run.
    #[cfg(all(not(feature = "simulated-machine"), not(target_os = "linux")))]
    let builder = builder.plugin(
        tauri_plugin_window_state::Builder::default()
            .with_state_flags(
                tauri_plugin_window_state::StateFlags::SIZE
                    | tauri_plugin_window_state::StateFlags::POSITION
                    | tauri_plugin_window_state::StateFlags::MAXIMIZED,
            )
            .build(),
    );
    // On Linux the plugin keeps the position only, in a file of its own; `linux::window_size`
    // keeps the size and the maximized state (see there for why).
    #[cfg(all(not(feature = "simulated-machine"), target_os = "linux"))]
    let builder = builder.plugin(
        tauri_plugin_window_state::Builder::default()
            .with_state_flags(tauri_plugin_window_state::StateFlags::POSITION)
            .with_filename("window-position.json")
            .build(),
    );
    builder
        .setup(|app| {
            match app.path().app_local_data_dir() {
                Ok(root) => nvidia_profiles::install_panic_log(root.join("logs").join("panic.log")),
                Err(error) => eprintln!("NvStrapsReBar panic log is unavailable: {error}"),
            }
            #[cfg(target_os = "linux")]
            if let Some(window) = app.get_webview_window("main") {
                linux::desktop::blend_title_bar(&window);
                #[cfg(not(feature = "simulated-machine"))]
                linux::window_size::keep(&window, app.path().app_config_dir().ok());
            }
            #[cfg(feature = "simulated-machine")]
            {
                simulated_machine::load()
                    .unwrap_or_else(|error| panic!("simulated machine startup failed: {error}"));
                app.get_webview_window("main")
                    .expect("the simulated machine needs the main window")
                    .set_title("NvStrapsReBar (simulated machine)")
                    .expect("failed to set the simulated-machine window title");
            }
            Ok(())
        })
        .manage(app::AppState::default())
        .invoke_handler(tauri::generate_handler![
            app::get_system_snapshot,
            app::refresh_system,
            app::validate_config,
            app::save_config,
            bar_settings_commands::save_bar_settings,
            settings_snapshot::export_bar_settings_snapshot,
            settings_snapshot::inspect_bar_settings_snapshot,
            app::request_elevation,
            external_boot::inspect_external_boot,
            external_boot::prepare_external_diagnostic,
            external_boot::read_external_report,
            external_boot::write_external_loader,
            external_boot::make_external_boot_permanent,
            external_boot::remove_external_boot,
            external_boot::save_external_certificate,
            external_boot::restart_for_external_boot,
            deployment::inspect_firmware_image,
            deployment::inspect_signed_firmware_update,
            deployment::analyze_legacy_firmware,
            deployment::create_machine_profile,
            deployment::list_machine_profiles,
            deployment::delete_machine_profile,
            deployment::get_deployment_plan,
            deployment::compare_machine_profile,
            deployment::prepare_firmware_artifact,
            deployment::export_deployment_package,
            deployment_workflow::get_recommended_deployment_config,
            deployment_workflow::save_deployment_config,
            deployment_workflow::preview_manual_deployment_step,
            deployment_workflow::confirm_manual_deployment_step,
            deployment_workflow::verify_deployment_driver,
            deployment_workflow::verify_configuration_reboot,
            reboot::preview_firmware_setup_reboot,
            reboot::reboot_to_firmware_setup,
            reboot::preview_configuration_reboot,
            reboot::reboot_after_configuration,
            resizable_bar_commands::inspect_resizable_bar_status,
            resizable_bar_commands::collect_nvidia_smi_evidence,
            nvidia_profiles::load_nvidia_game_settings,
            nvidia_profiles::set_nvidia_game_rebar,
            nvidia_profiles::add_nvidia_game_rebar,
            nvidia_profiles::set_nvidia_all_games_rebar,
            nvidia_profiles::undo_nvidia_game_changes,
            path_chooser::choose_path,
        ])
        .run(context)
        .expect("failed to run NvStrapsReBar");
}

#[cfg(test)]
mod tests {
    /// Before the page is drawn the window's own background shows. Left unset it is the desktop
    /// theme's (#353535 under Adwaita Dark), which flashed below the title bar at start-up on
    /// GNOME (issue #89). The main window gets the app's background colour, `--bg` in
    /// `src/styles.css`.
    #[test]
    fn main_window_background_is_the_app_background() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json");
        let main = config["app"]["windows"]
            .as_array()
            .and_then(|windows| windows.iter().find(|window| window["label"] == "main"))
            .expect("the main window");
        let bg = include_str!("../../src/styles.css")
            .lines()
            .find_map(|line| line.trim().strip_prefix("--bg: "))
            .expect("--bg in src/styles.css")
            .trim_end_matches(';');
        assert_eq!(main["backgroundColor"].as_str(), Some(bg));
    }
}
