use crate::config::PickerStyle;
use crate::controller::Controller;
use std::time::Instant;
use zbus::{Connection, interface};

pub const IPC_BUS_NAME: &str = "io.github.manfred_exz.HoldOn";
pub const IPC_OBJECT_PATH: &str = "/io/github/manfred_exz/HoldOn";
pub const IPC_INTERFACE: &str = "io.github.manfred_exz.HoldOn";

pub struct HoldOnService {
    controller: Controller,
}

impl HoldOnService {
    pub fn new(controller: Controller) -> Self {
        Self { controller }
    }
}

#[interface(name = "io.github.manfred_exz.HoldOn")]
impl HoldOnService {
    async fn tap(&self) {
        self.controller.handle_short_tap(Instant::now()).await;
    }

    async fn open_settings(&self) {
        self.controller.open_settings();
    }

    async fn open_picker(&self) {
        self.controller.open_picker().await;
    }

    async fn next_source(&self) -> bool {
        self.controller.handle_next_source().await
    }

    async fn clear_pin(&self) {
        self.controller.clear_selected_target().await;
    }

    async fn set_theme(&self, name: &str) -> String {
        if let Some(style) = PickerStyle::parse_loose(name) {
            self.controller.set_picker_style(style).await;
            style.id().to_string()
        } else {
            let next = self.controller.cycle_picker_style().await;
            next.id().to_string()
        }
    }

    async fn get_status_json(&self) -> String {
        let snap = self.controller.status_snapshot().await;
        serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".to_string())
    }

    async fn rescan_evdev(&self) {
        self.controller.trigger_evdev_rescan();
    }

    async fn quit(&self) {
        self.controller.request_quit();
    }
}

pub async fn register_service(conn: &Connection, controller: Controller) -> Result<(), String> {
    conn.object_server()
        .at(IPC_OBJECT_PATH, HoldOnService::new(controller))
        .await
        .map_err(|e| format!("Failed to register IPC object: {e}"))?;
    let reply = conn
        .request_name_with_flags(
            IPC_BUS_NAME,
            zbus::fdo::RequestNameFlags::DoNotQueue.into(),
        )
        .await
        .map_err(|e| format!("Failed to request D-Bus name: {e}"))?;
    if reply != zbus::fdo::RequestNameReply::PrimaryOwner {
        return Err("Another HoldOn instance is already running.".to_string());
    }
    Ok(())
}

pub async fn call_daemon_no_arg(method: &str) -> Result<(), String> {
    let conn = Connection::session()
        .await
        .map_err(|e| format!("Failed to connect to session D-Bus: {e}"))?;
    let proxy = zbus::Proxy::new(&conn, IPC_BUS_NAME, IPC_OBJECT_PATH, IPC_INTERFACE)
        .await
        .map_err(|e| format!("Failed to create D-Bus proxy: {e}"))?;
    proxy
        .call_method(method, &())
        .await
        .map_err(|e| format!("HoldOn daemon is not running (or call failed): {e}"))?;
    Ok(())
}

pub async fn call_daemon_string_arg(method: &str, arg: &str) -> Result<String, String> {
    let conn = Connection::session()
        .await
        .map_err(|e| format!("Failed to connect to session D-Bus: {e}"))?;
    let proxy = zbus::Proxy::new(&conn, IPC_BUS_NAME, IPC_OBJECT_PATH, IPC_INTERFACE)
        .await
        .map_err(|e| format!("Failed to create D-Bus proxy: {e}"))?;
    let reply: String = proxy
        .call(method, &(arg,))
        .await
        .map_err(|e| format!("HoldOn daemon is not running (or call failed): {e}"))?;
    Ok(reply)
}

pub async fn call_daemon_status() -> Result<String, String> {
    let conn = Connection::session()
        .await
        .map_err(|e| format!("Failed to connect to session D-Bus: {e}"))?;
    let proxy = zbus::Proxy::new(&conn, IPC_BUS_NAME, IPC_OBJECT_PATH, IPC_INTERFACE)
        .await
        .map_err(|e| format!("Failed to create D-Bus proxy: {e}"))?;
    let reply: String = proxy
        .call("GetStatusJson", &())
        .await
        .map_err(|e| format!("HoldOn daemon is not running (or call failed): {e}"))?;
    Ok(reply)
}

pub async fn call_daemon_next() -> Result<bool, String> {
    let conn = Connection::session()
        .await
        .map_err(|e| format!("Failed to connect to session D-Bus: {e}"))?;
    let proxy = zbus::Proxy::new(&conn, IPC_BUS_NAME, IPC_OBJECT_PATH, IPC_INTERFACE)
        .await
        .map_err(|e| format!("Failed to create D-Bus proxy: {e}"))?;
    let reply: bool = proxy
        .call("NextSource", &())
        .await
        .map_err(|e| format!("HoldOn daemon is not running (or call failed): {e}"))?;
    Ok(reply)
}
