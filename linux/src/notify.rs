use std::collections::HashMap;
use zbus::Connection;
use zbus::zvariant::Value;

pub async fn warn(conn: &Connection, body: &str) {
    let Ok(proxy) = zbus::Proxy::new(
        conn,
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    )
    .await
    else {
        return;
    };

    let actions: Vec<&str> = Vec::new();
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    let _ = proxy
        .call_method(
            "Notify",
            &("HoldOn", 0u32, "audio-x-generic", "HoldOn", body, actions, hints, 3000i32),
        )
        .await;
}
