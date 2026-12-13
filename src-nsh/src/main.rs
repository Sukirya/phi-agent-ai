#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

fn main() -> impl std::process::Termination {
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<phi_agent_nsh::App>()),
        platform::AppOptions {
            title: "Phi Agent".into(),
            data_dir: dirs::data_dir().map(|path| path.join("com.sukirya.phi.nsh")),
            app_id: "com.sukirya.phi.nsh".into(),
            size: (1140, 780),
            ..Default::default()
        },
    )
}
