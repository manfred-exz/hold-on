use base64::Engine;
use image::imageops::FilterType;
use percent_encoding::percent_decode_str;
use std::collections::HashMap;
use std::io::Read;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use zbus::Connection;
use zbus::zvariant::{OwnedValue, Value};

pub const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";
pub const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";
pub const MPRIS_ROOT_IFACE: &str = "org.mpris.MediaPlayer2";
pub const MPRIS_PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionId {
    pub bus_name: String,
    pub owner: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackStatus {
    Playing,
    Paused,
    Stopped,
}

impl PlaybackStatus {
    pub fn parse(s: &str) -> Self {
        match s {
            "Playing" => Self::Playing,
            "Paused" => Self::Paused,
            _ => Self::Stopped,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA8 pixels suitable for tiny-skia PixmapRef.
    pub premul_rgba: Vec<u8>,
    /// Unpremultiplied RGBA8 pixels for accent color sampling.
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct MediaChoice {
    pub session: SessionId,
    pub title: String,
    pub artist: String,
    pub app_name: String,
    pub playing: bool,
    pub thumbnail: Option<Arc<Thumbnail>>,
    pub accent_color: Rgba,
}

impl MediaChoice {
    pub fn subtitle(&self) -> String {
        if self.artist.trim().is_empty() {
            self.app_name.clone()
        } else {
            format!("{} · {}", self.artist, self.app_name)
        }
    }

    pub fn short_label(&self) -> String {
        if self.title.trim().is_empty() || self.title == self.app_name {
            self.app_name.clone()
        } else {
            format!("{} · {}", self.app_name, self.title)
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlayerControls {
    pub status: PlaybackStatus,
    pub can_control: bool,
    pub can_play: bool,
    pub can_pause: bool,
}

impl PlayerControls {
    pub fn is_controllable(&self) -> bool {
        if !self.can_control {
            return false;
        }
        match self.status {
            PlaybackStatus::Playing => self.can_pause || self.can_play,
            PlaybackStatus::Paused | PlaybackStatus::Stopped => self.can_play || self.can_pause,
        }
    }
}

#[derive(Clone)]
pub struct MprisClient {
    conn: Connection,
    blacklist: Arc<RwLock<Vec<String>>>,
    thumb_cache: Arc<Mutex<HashMap<String, Option<Arc<Thumbnail>>>>>,
}

const KNOWN_APPS: &[(&str, &str, &str)] = &[
    ("spotify", "Spotify", "Spotify"),
    ("chrome", "Chrome", "Chrome"),
    ("chromium", "Chromium", "Chromium"),
    ("msedge", "Edge", "Edge"),
    ("edge", "Edge", "Edge"),
    ("firefox", "Firefox", "Firefox"),
    ("zen", "Zen", "Zen"),
    ("brave", "Brave", "Brave"),
    ("opera", "Opera", "Opera"),
    ("vivaldi", "Vivaldi", "Vivaldi"),
    ("cloudmusic", "网易云音乐", "NetEase Music"),
    ("netease", "网易云音乐", "NetEase Music"),
    ("qqmusic", "QQ 音乐", "QQ Music"),
    ("yesplaymusic", "YesPlayMusic", "YesPlayMusic"),
    ("lx-music", "落雪音乐", "LX Music"),
    ("vlc", "VLC", "VLC"),
    ("mpv", "mpv", "mpv"),
    ("celluloid", "Celluloid", "Celluloid"),
    ("totem", "Videos", "Videos"),
    ("showtime", "Showtime", "Showtime"),
    ("amberol", "Amberol", "Amberol"),
    ("gapless", "Gapless", "Gapless"),
    ("g4music", "Gapless", "Gapless"),
    ("rhythmbox", "Rhythmbox", "Rhythmbox"),
    ("elisa", "Elisa", "Elisa"),
    ("audacious", "Audacious", "Audacious"),
    ("strawberry", "Strawberry", "Strawberry"),
    ("clementine", "Clementine", "Clementine"),
    ("lollypop", "Lollypop", "Lollypop"),
    ("deadbeef", "DeaDBeeF", "DeaDBeeF"),
    ("harmonoid", "Harmonoid", "Harmonoid"),
    ("feishin", "Feishin", "Feishin"),
    ("cider", "Cider", "Cider"),
    ("youtube-music", "YouTube Music", "YouTube Music"),
    ("bilibili", "哔哩哔哩", "Bilibili"),
    ("telegram", "Telegram", "Telegram"),
    ("discord", "Discord", "Discord"),
    ("vesktop", "Vesktop", "Vesktop"),
    ("kdeconnect", "KDE Connect", "KDE Connect"),
    ("playerctld", "playerctld", "playerctld"),
];

const FALLBACK_PALETTE: &[Rgba] = &[
    Rgba::rgb(56, 189, 248),
    Rgba::rgb(242, 184, 75),
    Rgba::rgb(244, 63, 94),
    Rgba::rgb(168, 85, 247),
    Rgba::rgb(34, 197, 94),
    Rgba::rgb(249, 115, 22),
];

impl MprisClient {
    pub fn new(conn: Connection) -> Self {
        Self {
            conn,
            blacklist: Default::default(),
            thumb_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn set_blacklist(&self, rules: &[String]) {
        *self.blacklist.write().unwrap() = rules.to_vec();
    }

    pub fn allowed(&self, name: &str) -> bool {
        !self.blacklist.read().unwrap().iter().any(|rule| same_source(rule, name))
    }

    pub async fn list_sessions(&self) -> zbus::Result<Vec<SessionId>> {
        let mut sessions = self.all_sessions().await?;
        sessions.retain(|s| self.allowed(&s.bus_name));
        Ok(sessions)
    }

    /// Includes excluded players for the settings panel.
    pub async fn all_sessions(&self) -> zbus::Result<Vec<SessionId>> {
        let dbus = zbus::fdo::DBusProxy::new(&self.conn).await?;
        let names = dbus.list_names().await?;
        let mut sessions = Vec::new();
        for name in names {
            let s = name.as_str();
            if !s.starts_with(MPRIS_PREFIX) {
                continue;
            }
            // Skip playerctld meta-proxy to avoid duplicating the real player.
            if s == "org.mpris.MediaPlayer2.playerctld" {
                continue;
            }
            if let Ok(owner) = dbus.get_name_owner(name.clone().into()).await {
                sessions.push(SessionId {
                    bus_name: s.to_string(),
                    owner: owner.to_string(),
                });
            }
        }
        sessions.sort_by(|a, b| a.bus_name.cmp(&b.bus_name));
        Ok(sessions)
    }

    pub async fn contains(&self, target: &SessionId) -> bool {
        if !self.allowed(&target.bus_name) { return false; }
        let Ok(dbus) = zbus::fdo::DBusProxy::new(&self.conn).await else {
            return false;
        };
        let Ok(bus_name) = zbus::names::BusName::try_from(target.bus_name.as_str()) else {
            return false;
        };
        match dbus.get_name_owner(bus_name).await {
            Ok(owner) => owner.as_str() == target.owner,
            Err(_) => false,
        }
    }

    pub async fn get_controls(&self, bus_name: &str) -> Option<PlayerControls> {
        let props = self.get_all_properties(bus_name, MPRIS_PLAYER_IFACE).await?;
        let status = props
            .get("PlaybackStatus")
            .and_then(value_as_str)
            .map(PlaybackStatus::parse)
            .unwrap_or(PlaybackStatus::Stopped);
        let can_control = props
            .get("CanControl")
            .and_then(value_as_bool)
            .unwrap_or(true);
        let can_play = props
            .get("CanPlay")
            .and_then(value_as_bool)
            .unwrap_or(true);
        let can_pause = props
            .get("CanPause")
            .and_then(value_as_bool)
            .unwrap_or(true);
        Some(PlayerControls {
            status,
            can_control,
            can_play,
            can_pause,
        })
    }

    pub async fn is_playing(&self, bus_name: &str) -> bool {
        self.get_controls(bus_name)
            .await
            .is_some_and(|c| c.status == PlaybackStatus::Playing)
    }

    pub async fn can_control(&self, bus_name: &str) -> bool {
        self.get_controls(bus_name)
            .await
            .is_some_and(|c| c.is_controllable())
    }

    pub async fn find_playing_session(
        &self,
        preferred: Option<&SessionId>,
    ) -> Option<SessionId> {
        if let Some(pref) = preferred {
            if self.contains(pref).await {
                if let Some(ctrl) = self.get_controls(&pref.bus_name).await {
                    if ctrl.status == PlaybackStatus::Playing && ctrl.is_controllable() {
                        return Some(pref.clone());
                    }
                }
            }
        }
        let sessions = self.list_sessions().await.ok()?;
        for s in sessions {
            if let Some(ctrl) = self.get_controls(&s.bus_name).await {
                if ctrl.status == PlaybackStatus::Playing && ctrl.is_controllable() {
                    return Some(s);
                }
            }
        }
        None
    }

    pub async fn toggle(&self, bus_name: &str) -> bool {
        let Some(ctrl) = self.get_controls(bus_name).await else {
            return false;
        };
        if !ctrl.is_controllable() {
            return false;
        }
        if ctrl.status == PlaybackStatus::Playing {
            if ctrl.can_pause && self.call_player_method(bus_name, "Pause").await {
                return true;
            }
            return self.call_player_method(bus_name, "PlayPause").await;
        } else {
            if ctrl.can_play && self.call_player_method(bus_name, "Play").await {
                return true;
            }
            return self.call_player_method(bus_name, "PlayPause").await;
        }
    }

    pub async fn pause(&self, bus_name: &str) -> bool {
        let Some(ctrl) = self.get_controls(bus_name).await else {
            return false;
        };
        if ctrl.status != PlaybackStatus::Playing || !ctrl.is_controllable() {
            return false;
        }
        if ctrl.can_pause && self.call_player_method(bus_name, "Pause").await {
            return true;
        }
        self.call_player_method(bus_name, "PlayPause").await
    }

    pub async fn try_ensure_playing(&self, bus_name: &str) -> bool {
        let Some(ctrl) = self.get_controls(bus_name).await else {
            return false;
        };
        if !ctrl.is_controllable() {
            return false;
        }
        if ctrl.status == PlaybackStatus::Playing {
            return true;
        }
        if ctrl.can_play && self.call_player_method(bus_name, "Play").await {
            return true;
        }
        self.call_player_method(bus_name, "PlayPause").await
    }

    async fn call_player_method(&self, bus_name: &str, method: &str) -> bool {
        let Ok(proxy) = zbus::Proxy::new(
            &self.conn,
            bus_name,
            MPRIS_PATH,
            MPRIS_PLAYER_IFACE,
        )
        .await
        else {
            return false;
        };
        self.allowed(bus_name) && proxy.call_method(method, &()).await.is_ok()
    }

    pub async fn get_short_label(&self, bus_name: &str, is_english: bool) -> String {
        let identity = self.get_identity(bus_name).await;
        let app_name = format_app_name(bus_name, identity.as_deref(), is_english);
        let title = self
            .get_all_properties(bus_name, MPRIS_PLAYER_IFACE)
            .await
            .and_then(|p| extract_metadata_title(&p));
        match title {
            Some(t) if !t.is_empty() && t != app_name => format!("{app_name} · {t}"),
            _ => app_name,
        }
    }

    pub async fn get_choices(&self, is_english: bool) -> zbus::Result<Vec<MediaChoice>> {
        let sessions = self.list_sessions().await?;
        let mut handles = Vec::with_capacity(sessions.len());
        for session in sessions {
            let client = self.clone();
            handles.push(tokio::spawn(async move {
                client.describe_session(session, is_english).await
            }));
        }
        let mut results = Vec::new();
        for handle in handles {
            if let Ok(Some(choice)) = handle.await {
                results.push(choice);
            }
        }
        Ok(results)
    }

    async fn describe_session(
        &self,
        session: SessionId,
        is_english: bool,
    ) -> Option<MediaChoice> {
        let player_props = self
            .get_all_properties(&session.bus_name, MPRIS_PLAYER_IFACE)
            .await?;
        let status = player_props
            .get("PlaybackStatus")
            .and_then(value_as_str)
            .map(PlaybackStatus::parse)
            .unwrap_or(PlaybackStatus::Stopped);
        let can_control = player_props
            .get("CanControl")
            .and_then(value_as_bool)
            .unwrap_or(true);
        let can_play = player_props
            .get("CanPlay")
            .and_then(value_as_bool)
            .unwrap_or(true);
        let can_pause = player_props
            .get("CanPause")
            .and_then(value_as_bool)
            .unwrap_or(true);

        let ctrl = PlayerControls {
            status,
            can_control,
            can_play,
            can_pause,
        };
        if !ctrl.is_controllable() {
            return None;
        }

        let identity = self.get_identity(&session.bus_name).await;
        let app_name = format_app_name(&session.bus_name, identity.as_deref(), is_english);

        let title = extract_metadata_title(&player_props)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| app_name.clone());
        let artist = extract_metadata_artist(&player_props).unwrap_or_default();
        let art_url = extract_metadata_art_url(&player_props);

        let thumbnail = match art_url {
            Some(url) if !url.is_empty() => self.load_thumbnail(&url).await,
            _ => None,
        };

        let accent_color = extract_accent_color(thumbnail.as_deref(), &app_name);

        Some(MediaChoice {
            session,
            title,
            artist,
            app_name,
            playing: status == PlaybackStatus::Playing,
            thumbnail,
            accent_color,
        })
    }

    async fn get_identity(&self, bus_name: &str) -> Option<String> {
        let props = self.get_all_properties(bus_name, MPRIS_ROOT_IFACE).await?;
        props
            .get("Identity")
            .and_then(value_as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    async fn get_all_properties(
        &self,
        bus_name: &str,
        interface: &str,
    ) -> Option<HashMap<String, OwnedValue>> {
        let proxy = zbus::fdo::PropertiesProxy::builder(&self.conn)
            .destination(bus_name)
            .ok()?
            .path(MPRIS_PATH)
            .ok()?
            .build()
            .await
            .ok()?;
        let iface_name = zbus::names::InterfaceName::try_from(interface).ok()?;
        tokio::time::timeout(Duration::from_millis(800), proxy.get_all(iface_name))
            .await
            .ok()?
            .ok()
    }

    async fn load_thumbnail(&self, art_url: &str) -> Option<Arc<Thumbnail>> {
        if let Ok(cache) = self.thumb_cache.lock() {
            if let Some(cached) = cache.get(art_url) {
                return cached.clone();
            }
        }

        let url = art_url.to_string();
        let loaded = tokio::task::spawn_blocking(move || fetch_and_decode_thumbnail(&url))
            .await
            .ok()
            .flatten()
            .map(Arc::new);

        if let Ok(mut cache) = self.thumb_cache.lock() {
            if cache.len() >= 64 {
                cache.clear();
            }
            cache.insert(art_url.to_string(), loaded.clone());
        }
        loaded
    }
}

fn fetch_and_decode_thumbnail(art_url: &str) -> Option<Thumbnail> {
    let bytes = if let Some(path_part) = art_url.strip_prefix("file://") {
        let decoded = percent_decode_str(path_part).decode_utf8().ok()?;
        std::fs::read(decoded.as_ref()).ok()?
    } else if let Some(rest) = art_url.strip_prefix("data:") {
        let (_, payload) = rest.split_once(";base64,")?;
        base64::engine::general_purpose::STANDARD
            .decode(payload.trim())
            .ok()?
    } else if art_url.starts_with("http://") || art_url.starts_with("https://") {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_millis(1200))
            .timeout_read(Duration::from_millis(1800))
            .build();
        let resp = agent.get(art_url).call().ok()?;
        let mut buf = Vec::new();
        resp.into_reader().take(4 * 1024 * 1024).read_to_end(&mut buf).ok()?;
        buf
    } else if std::path::Path::new(art_url).exists() {
        std::fs::read(art_url).ok()?
    } else {
        return None;
    };

    if bytes.is_empty() {
        return None;
    }

    let img = image::load_from_memory(&bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }

    let square = w.min(h);
    let x = (w - square) / 2;
    let y = (h - square) / 2;
    let cropped = img.crop_imm(x, y, square, square);
    const TARGET: u32 = 144;
    let resized = cropped
        .resize_exact(TARGET, TARGET, FilterType::Triangle)
        .to_rgba8();
    let rgba = resized.into_raw();

    let mut premul_rgba = Vec::with_capacity(rgba.len());
    for chunk in rgba.chunks_exact(4) {
        let a = chunk[3] as u16;
        premul_rgba.push(((chunk[0] as u16 * a + 127) / 255) as u8);
        premul_rgba.push(((chunk[1] as u16 * a + 127) / 255) as u8);
        premul_rgba.push(((chunk[2] as u16 * a + 127) / 255) as u8);
        premul_rgba.push(chunk[3]);
    }

    Some(Thumbnail {
        width: TARGET,
        height: TARGET,
        premul_rgba,
        rgba,
    })
}

fn extract_accent_color(thumb: Option<&Thumbnail>, app_name: &str) -> Rgba {
    if let Some(t) = thumb {
        let mut r_sum = 0.0_f64;
        let mut g_sum = 0.0_f64;
        let mut b_sum = 0.0_f64;
        let mut weight_sum = 0.0_f64;
        let step = (t.width / 12).max(4);
        let mut y = step / 2;
        while y < t.height {
            let mut x = step / 2;
            while x < t.width {
                let idx = ((y * t.width + x) * 4) as usize;
                let r = t.rgba[idx];
                let g = t.rgba[idx + 1];
                let b = t.rgba[idx + 2];
                let a = t.rgba[idx + 3];
                if a >= 128 {
                    let max = r.max(g).max(b);
                    let min = r.min(g).min(b);
                    let sat = if max == 0 {
                        0.0
                    } else {
                        (max - min) as f64 / max as f64
                    };
                    let luma = (0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64) / 255.0;
                    if (0.12..=0.92).contains(&luma) {
                        let weight = 0.25 + sat * sat * 2.5;
                        r_sum += r as f64 * weight;
                        g_sum += g as f64 * weight;
                        b_sum += b as f64 * weight;
                        weight_sum += weight;
                    }
                }
                x += step;
            }
            y += step;
        }

        if weight_sum > 0.5 {
            let mut r = (r_sum / weight_sum).clamp(0.0, 255.0) as u8;
            let mut g = (g_sum / weight_sum).clamp(0.0, 255.0) as u8;
            let mut b = (b_sum / weight_sum).clamp(0.0, 255.0) as u8;
            let peak = r.max(g).max(b);
            if peak > 0 && peak < 165 {
                let boost = 165.0 / peak as f64;
                r = ((r as f64 * boost).min(255.0)) as u8;
                g = ((g as f64 * boost).min(255.0)) as u8;
                b = ((b as f64 * boost).min(255.0)) as u8;
            }
            return Rgba::rgb(r, g, b);
        }
    }

    let mut hash: u32 = 17;
    for ch in app_name.chars() {
        hash = hash.wrapping_mul(31).wrapping_add(ch as u32);
    }
    FALLBACK_PALETTE[(hash & 0x7FFF_FFFF) as usize % FALLBACK_PALETTE.len()]
}

/// Keep dotted application IDs, dropping only per-process instance components.
pub fn source_id(name: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    let suffix = lower.strip_prefix("org.mpris.mediaplayer2.").unwrap_or(&lower);
    let mut parts = suffix.split('.');
    let mut id = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        if part.starts_with("instance") || part.strip_prefix("pid").unwrap_or(part).parse::<u64>().is_ok() {
            break;
        }
        id.push('.');
        id.push_str(part);
    }
    id
}

pub fn same_source(a: &str, b: &str) -> bool {
    let id = source_id(a);
    !id.is_empty() && id == source_id(b)
}

pub fn format_app_name(bus_name: &str, identity: Option<&str>, is_english: bool) -> String {
    let raw_suffix = bus_name.strip_prefix(MPRIS_PREFIX).unwrap_or(bus_name);
    let candidate = identity.unwrap_or(raw_suffix);
    let combined_lower = format!("{} {}", raw_suffix, candidate).to_ascii_lowercase();

    for &(key, display_zh, display_en) in KNOWN_APPS {
        if combined_lower.contains(key) {
            return if is_english { display_en } else { display_zh }.to_string();
        }
    }

    if let Some(id) = identity {
        let trimmed = id.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }

    // Strip ".instance1234" suffix commonly added by browsers/mpv
    let base = raw_suffix
        .split(".instance")
        .next()
        .unwrap_or(raw_suffix)
        .trim();
    if base.is_empty() {
        return if is_english {
            "Unknown App".to_string()
        } else {
            "未知应用".to_string()
        };
    }

    let mut chars = base.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => base.to_string(),
    }
}

fn unwrap_variant<'a>(mut v: &'a Value<'a>) -> &'a Value<'a> {
    while let Value::Value(inner) = v {
        v = inner;
    }
    v
}

fn value_as_str(v: &OwnedValue) -> Option<&str> {
    if let Value::Str(s) = unwrap_variant(&**v) {
        Some(s.as_str())
    } else {
        None
    }
}

fn value_as_bool(v: &OwnedValue) -> Option<bool> {
    if let Value::Bool(b) = unwrap_variant(&**v) {
        Some(*b)
    } else {
        bool::try_from(v).ok()
    }
}

fn extract_metadata_map<'a>(
    props: &'a HashMap<String, OwnedValue>,
) -> Option<&'a zbus::zvariant::Dict<'a, 'a>> {
    let meta = props.get("Metadata")?;
    let val = unwrap_variant(&**meta);
    if let Value::Dict(dict) = val {
        Some(dict)
    } else {
        None
    }
}

fn dict_get_value<'a>(dict: &'a zbus::zvariant::Dict<'a, 'a>, key: &str) -> Option<&'a Value<'a>> {
    for (k, v) in dict.iter() {
        if let Value::Str(ks) = unwrap_variant(k) {
            if ks.as_str() == key {
                return Some(unwrap_variant(v));
            }
        }
    }
    None
}

fn dict_get_str(dict: &zbus::zvariant::Dict<'_, '_>, key: &str) -> Option<String> {
    let v = dict_get_value(dict, key)?;
    if let Value::Str(s) = v {
        Some(s.as_str().trim().to_string())
    } else {
        None
    }
}

fn extract_metadata_title(props: &HashMap<String, OwnedValue>) -> Option<String> {
    let dict = extract_metadata_map(props)?;
    dict_get_str(dict, "xesam:title")
}

fn extract_metadata_artist(props: &HashMap<String, OwnedValue>) -> Option<String> {
    let dict = extract_metadata_map(props)?;
    let v = dict_get_value(dict, "xesam:artist")?;
    match v {
        Value::Array(arr) => {
            let parts: Vec<String> = arr
                .iter()
                .filter_map(|item| match unwrap_variant(item) {
                    Value::Str(s) => {
                        let t = s.as_str().trim();
                        if t.is_empty() {
                            None
                        } else {
                            Some(t.to_string())
                        }
                    }
                    _ => None,
                })
                .collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join(", "))
            }
        }
        Value::Str(s) => {
            let t = s.as_str().trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        _ => None,
    }
}

fn extract_metadata_art_url(props: &HashMap<String, OwnedValue>) -> Option<String> {
    let dict = extract_metadata_map(props)?;
    dict_get_str(dict, "mpris:artUrl")
}

#[cfg(test)]
mod source_tests {
    use super::*;

    #[test]
    fn matches_player_across_instances_only() {
        assert!(same_source("NectarLink", "org.mpris.MediaPlayer2.nectarlink"));
        assert!(same_source("chromium.instance12", "org.mpris.MediaPlayer2.chromium.instance456"));
        assert!(same_source("vlc", "vlc.pid123"));
        assert!(!same_source("nectarlink", "nectarlink_player"));
        assert!(!same_source("com.github.neithern.g4music", "com.github.other"));
        assert!(!same_source("", "vlc"));
    }
}
