mod config;
mod controller;
mod evdev_hook;
mod evdev_setup;
mod ipc;
mod mpris;
mod notify;
mod picker_ui;
mod render;
mod strings;
mod tray;
mod settings;

use clap::{Parser, Subcommand};
use config::Config;
use controller::{Controller, UiCommand};
use mpris::MprisClient;
use picker_ui::PickerApp;
use tokio::sync::mpsc;
use winit::event_loop::EventLoop;
use zbus::Connection;

#[derive(Parser, Debug)]
#[command(
    name = "holdon",
    version,
    about = "Predictable Play/Pause controller & floating Media Picker for Linux (MPRIS2)"
)]
struct Cli {
    /// Disable system tray icon when running daemon
    #[arg(long)]
    no_tray: bool,

    /// Disable evdev listener for this run (shortcut/CLI mode only)
    #[arg(long)]
    no_evdev: bool,

    /// Grab evdev devices exclusively and re-emit non-media keys via /dev/uinput
    #[arg(long)]
    evdev_grab: bool,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Short-tap Play/Pause (toggle pinned/active media; repeat within 2s to switch source)
    Tap,
    /// Open the floating Media Picker HUD
    Picker,
    /// Open the settings window
    Settings,
    /// Immediately switch to and pin the next playable media source
    Next,
    /// Clear the pinned media target
    Clear,
    /// Switch or cycle HUD theme (midnight-vinyl | swiss-mono | cover-flow | hi-fi-vfd | split-stage)
    Theme {
        /// Theme name (omit to cycle to the next theme)
        name: Option<String>,
    },
    /// Show current HoldOn daemon status (JSON)
    Status,
    /// One-step install of udev uaccess rules for instant evdev long-press (no logout needed)
    SetupEvdev,
    /// Remove HoldOn udev rules and restore GNOME default Play/Pause shortcuts
    ResetEvdev,
    /// Print instructions for configuring evdev long-press permissions & GNOME/KDE shortcuts
    SetupHelp,
    /// Quit the running HoldOn daemon
    Quit,
}

fn main() {
    let cli = Cli::parse();

    if let Some(cmd) = cli.command {
        run_cli_subcommand(cmd);
        return;
    }

    if let Err(err) = run_daemon(cli.no_tray, cli.no_evdev, cli.evdev_grab) {
        eprintln!("HoldOn: {err}");
        std::process::exit(1);
    }
}

fn run_cli_subcommand(cmd: Command) {
    match cmd {
        Command::SetupHelp => {
            print_setup_help();
            return;
        }
        Command::SetupEvdev => {
            run_setup_evdev();
            return;
        }
        Command::ResetEvdev => {
            run_reset_evdev();
            return;
        }
        _ => {}
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");

    let res = rt.block_on(async {
        match cmd {
            Command::Tap => ipc::call_daemon_no_arg("Tap").await,
            Command::Settings => ipc::call_daemon_no_arg("OpenSettings").await,
            Command::Picker => ipc::call_daemon_no_arg("OpenPicker").await,
            Command::Next => ipc::call_daemon_next().await.map(|switched| {
                if !switched {
                    println!("No other playable media source found.");
                }
            }),
            Command::Clear => ipc::call_daemon_no_arg("ClearPin").await,
            Command::Theme { name } => ipc::call_daemon_string_arg(
                "SetTheme",
                name.as_deref().unwrap_or(""),
            )
            .await
            .map(|applied| println!("Theme: {applied}")),
            Command::Status => ipc::call_daemon_status()
                .await
                .map(|json| println!("{json}")),
            Command::Quit => ipc::call_daemon_no_arg("Quit").await,
            Command::SetupHelp | Command::SetupEvdev | Command::ResetEvdev => Ok(()),
        }
    });

    if let Err(err) = res {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}

fn run_setup_evdev() {
    println!("Installing udev uaccess rule to {}...", evdev_setup::UDEV_RULE_PATH);
    if let Err(err) = evdev_setup::install_udev_rule(false) {
        eprintln!("Failed to install udev rule: {err}");
        std::process::exit(1);
    }
    println!("udev rule installed and triggered (takes effect immediately, no logout needed).");

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    if rt.block_on(ipc::call_daemon_no_arg("RescanEvdev")).is_ok() {
        std::thread::sleep(std::time::Duration::from_millis(500));
        if let Ok(json) = rt.block_on(ipc::call_daemon_status()) {
            println!("Running HoldOn daemon refreshed:\n{json}");
            return;
        }
    }
    println!("Done! Start HoldOn (`holdon`) and hardware Play/Pause short-tap & 500ms hold will work automatically.");
}

fn run_reset_evdev() {
    if evdev_setup::is_udev_rule_installed() {
        println!("Removing {}...", evdev_setup::UDEV_RULE_PATH);
        if let Err(err) = evdev_setup::remove_udev_rule(false) {
            eprintln!("Warning: could not remove udev rule: {err}");
        }
    }
    if evdev_setup::restore_gnome_play_keys() {
        println!("Restored GNOME default Play/Pause media keys.");
    }
    println!("evdev setup reset complete.");
}

fn run_daemon(no_tray: bool, no_evdev: bool, evdev_grab: bool) -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| format!("Failed to initialize async runtime: {e}"))?;

    let mut cfg = Config::load();
    if no_evdev {
        cfg.evdev_enabled = false;
    }
    if evdev_grab {
        cfg.evdev_grab = true;
    }

    let (ui_tx, ui_rx) = mpsc::unbounded_channel::<UiCommand>();

    let controller = rt.block_on(async {
        let conn = Connection::session()
            .await
            .map_err(|e| format!("Failed to connect to session D-Bus: {e}"))?;

        let mpris = MprisClient::new(conn.clone());
        let (controller, tray_rx, evdev_cfg_rx, evdev_rescan) =
            Controller::new(mpris, cfg, ui_tx);

        // Claim single-instance D-Bus name and register IPC interface.
        ipc::register_service(&conn, controller.clone()).await?;

        controller.initialize().await;
        controller.spawn_mpris_watcher();

        if !no_tray {
            tray::spawn_tray(controller.clone(), tray_rx);
        }
        evdev_hook::spawn_evdev_listener(controller.clone(), evdev_cfg_rx, evdev_rescan);

        // Gracefully quit on SIGINT/SIGTERM so GNOME media keys are restored cleanly.
        let sig_ctrl = controller.clone();
        tokio::spawn(async move {
            let mut sigterm =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = async {
                    if let Some(ref mut s) = sigterm {
                        s.recv().await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                } => {}
            }
            sig_ctrl.request_quit();
        });

        Ok::<_, String>(controller)
    })?;

    let event_loop = EventLoop::<UiCommand>::with_user_event()
        .build()
        .map_err(|e| format!("Failed to create display event loop: {e}"))?;
    let proxy = event_loop.create_proxy();

    rt.spawn(async move {
        picker_ui::spawn_ui_bridge(ui_rx, proxy);
    });

    let run_res = PickerApp::run(event_loop, controller.clone(), rt.handle().clone());
    controller.cleanup_on_exit();
    run_res
}

fn print_setup_help() {
    println!(
        r#"HoldOn Linux Setup Guide
========================

1) Shortcut / CLI mode (Zero extra permissions — works on GNOME, KDE, Hyprland, Sway, X11):
   Start the daemon:
     holdon

   Bind desktop custom shortcuts to:
     holdon tap      # Short-tap Play/Pause (repeat within 2s for next media source)
     holdon picker   # Open floating Media Picker HUD
     holdon next     # Jump directly to next playable source

2) evdev Long-Press mode (Restores 500ms hold on hardware Play/Pause key):
   Easiest way (NO logout or reboot required!):
     - Click "Setup evdev Permissions..." in HoldOn Settings, OR run:
         holdon setup-evdev

   This installs `/etc/udev/rules.d/72-holdon-input.rules` using systemd's `uaccess`
   ACL and triggers udev immediately. On GNOME, HoldOn automatically unbinds the
   conflicting system Play/Pause shortcut while evdev is active, and automatically
   restores it whenever you disable evdev or exit HoldOn!

   On KDE Plasma:
     System Settings -> Shortcuts -> Media Controller -> uncheck Play/Pause

   To revert udev rules and restore GNOME defaults at any time:
     holdon reset-evdev

   Optional exclusive grab mode (swallows KEY_PLAYPAUSE without changing DE shortcuts):
     Enable "Exclusive Key Grab (uinput)" in Settings or run:
       holdon --evdev-grab

3) GNOME System Tray Icon:
   Stock GNOME Shell hides AppIndicator tray icons unless you install the extension:
     "AppIndicator and KStatusNotifierItem Support"
"#
    );
}
