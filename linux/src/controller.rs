use crate::config::{self, AppLanguage, Config, PickerStyle};
use crate::evdev_setup;
use crate::mpris::{MPRIS_PATH, MPRIS_PLAYER_IFACE, MPRIS_PREFIX, MediaChoice, MprisClient, PlaybackStatus, SessionId};
use crate::notify;
use crate::mpris::{source_id, same_source};
use crate::strings::Strings;
use futures_util::StreamExt;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Notify, Semaphore, mpsc, watch};
use zbus::MatchRule;
use zbus::message::Type as MessageType;

const CONTINUOUS_TAP_WINDOW: Duration = Duration::from_secs(2);
const AUTO_PAUSE_BOUNCE_GUARD: Duration = Duration::from_millis(1200);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvdevStatus {
    Disabled,
    Active(usize),
    NoPermission,
    NoDevices,
}

#[derive(Debug, Clone)]
pub enum UiCommand {
    OpenSettings,
    RefreshSettings,
    OpenPicker {
        request_id: u64,
        style: PickerStyle,
        language: AppLanguage,
        locked: Option<SessionId>,
        initial_choices: Option<Vec<MediaChoice>>,
        playing_first: bool,
        preferred: Option<SessionId>,
    },
    PopulatePicker {
        request_id: u64,
        choices: Vec<MediaChoice>,
        playing_first: bool,
        preferred: Option<SessionId>,
        locked: Option<SessionId>,
    },
    PickerMessage {
        request_id: u64,
        message: String,
        loading: bool,
    },
    ApplyStyle(PickerStyle),
    ApplyLanguage(AppLanguage),
    ClosePicker,
    Quit,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusSnapshot {
    pub blacklist: Vec<String>,
    pub pinned_bus: Option<String>,
    pub pinned_label: Option<String>,
    pub last_played_label: Option<String>,
    pub picker_style: String,
    pub language: String,
    pub single_playback: bool,
    pub double_tap_next_source: bool,
    pub playing_first: bool,
    pub evdev_enabled: bool,
    pub evdev_status: String,
    pub autostart: bool,
}

#[derive(Debug, Clone)]
pub struct TrayState {
    pub sources: Vec<String>,
    pub locked: bool,
    pub selected_label: Option<String>,
    pub last_played_label: Option<String>,
    pub config: Config,
    pub evdev_status: EvdevStatus,
    pub autostart: bool,
}

struct InnerState {
    config: Config,
    selected: Option<SessionId>,
    selected_label: Option<String>,
    last_played: Option<SessionId>,
    last_played_label: Option<String>,
    last_tap_target: Option<SessionId>,
    previous_tap_started: Option<Instant>,
    owner_to_session: HashMap<String, SessionId>,
    last_known_status: HashMap<SessionId, PlaybackStatus>,
    recently_auto_paused: HashMap<SessionId, Instant>,
    evdev_status: EvdevStatus,
    gnome_keys_unbound_by_us: bool,
    picker_request_id: u64,
}

#[derive(Clone)]
pub struct Controller {
    mpris: MprisClient,
    state: Arc<Mutex<InnerState>>,
    toggle_gate: Arc<Semaphore>,
    ui_tx: mpsc::UnboundedSender<UiCommand>,
    tray_tx: watch::Sender<TrayState>,
    evdev_cfg_tx: watch::Sender<(bool, bool)>,
    evdev_rescan: Arc<Notify>,
}

impl Controller {
    pub fn new(
        mpris: MprisClient,
        config: Config,
        ui_tx: mpsc::UnboundedSender<UiCommand>,
    ) -> (
        Self,
        watch::Receiver<TrayState>,
        watch::Receiver<(bool, bool)>,
        Arc<Notify>,
    ) {
        let initial_evdev_status = if config.evdev_enabled {
            EvdevStatus::NoDevices
        } else {
            EvdevStatus::Disabled
        };
        mpris.set_blacklist(&config.blacklist);
        let initial_tray = TrayState {
            sources: Vec::new(),
            locked: false,
            selected_label: None,
            last_played_label: None,
            config: config.clone(),
            evdev_status: initial_evdev_status.clone(),
            autostart: config::is_autostart_enabled(),
        };
        let (tray_tx, tray_rx) = watch::channel(initial_tray);
        let (evdev_cfg_tx, evdev_cfg_rx) =
            watch::channel((config.evdev_enabled, config.evdev_grab));
        let evdev_rescan = Arc::new(Notify::new());

        let inner = InnerState {
            config,
            selected: None,
            selected_label: None,
            last_played: None,
            last_played_label: None,
            last_tap_target: None,
            previous_tap_started: None,
            owner_to_session: HashMap::new(),
            last_known_status: HashMap::new(),
            recently_auto_paused: HashMap::new(),
            evdev_status: initial_evdev_status,
            gnome_keys_unbound_by_us: false,
            picker_request_id: 0,
        };

        let controller = Self {
            mpris,
            state: Arc::new(Mutex::new(inner)),
            toggle_gate: Arc::new(Semaphore::new(1)),
            ui_tx,
            tray_tx,
            evdev_cfg_tx,
            evdev_rescan: evdev_rescan.clone(),
        };
        (controller, tray_rx, evdev_cfg_rx, evdev_rescan)
    }

    pub async fn initialize(&self) {
        let _permit = self.toggle_gate.acquire().await;
        self.sync_tracked_sessions(false).await;
        if let Some(playing) = self.mpris.find_playing_session(None).await {
            self.remember_last_played(playing).await;
        }
        self.publish_tray_state().await;
    }

    pub fn spawn_mpris_watcher(&self) {
        let ctrl = self.clone();
        tokio::spawn(async move {
            let conn = ctrl.mpris.connection().clone();
            let dbus_rule = MatchRule::builder()
                .msg_type(MessageType::Signal)
                .sender("org.freedesktop.DBus")
                .and_then(|b| b.interface("org.freedesktop.DBus"))
                .and_then(|b| b.member("NameOwnerChanged"));
            let props_rule = MatchRule::builder()
                .msg_type(MessageType::Signal)
                .interface("org.freedesktop.DBus.Properties")
                .and_then(|b| b.member("PropertiesChanged"))
                .and_then(|b| b.path(MPRIS_PATH));

            let Ok(dbus_rule) = dbus_rule else { return };
            let Ok(props_rule) = props_rule else { return };

            let Ok(mut dbus_stream) =
                zbus::MessageStream::for_match_rule(dbus_rule.build(), &conn, Some(64)).await
            else {
                return;
            };
            let Ok(mut props_stream) =
                zbus::MessageStream::for_match_rule(props_rule.build(), &conn, Some(128)).await
            else {
                return;
            };

            loop {
                tokio::select! {
                    Some(msg) = dbus_stream.next() => {
                        let Ok(msg) = msg else { continue };
                        if let Ok((name, _old_owner, _new_owner)) = msg.body().deserialize::<(String, String, String)>() {
                            if name.starts_with(MPRIS_PREFIX) && name != "org.mpris.MediaPlayer2.playerctld" {
                                let _permit = ctrl.toggle_gate.acquire().await;
                                let enforce = {
                                    let st = ctrl.state.lock().await;
                                    st.config.single_playback
                                };
                                ctrl.sync_tracked_sessions(enforce).await;
                            }
                        }
                    }
                    Some(msg) = props_stream.next() => {
                        let Ok(msg) = msg else { continue };
                        let sender = msg.header().sender().map(|s| s.to_string());
                        if let Ok((iface, changed, _invalidated)) = msg.body().deserialize::<(
                            String,
                            HashMap<String, zbus::zvariant::OwnedValue>,
                            Vec<String>,
                        )>() {
                            if iface == MPRIS_PLAYER_IFACE {
                                if let Some(status_val) = changed.get("PlaybackStatus") {
                                    if let Ok(status_str) = status_val.downcast_ref::<zbus::zvariant::Str>() {
                                        let status = PlaybackStatus::parse(status_str.as_str());
                                        if let Some(owner) = sender {
                                            ctrl.handle_playback_status_changed(&owner, status).await;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    else => break,
                }
            }
        });
    }

    async fn sync_tracked_sessions(&self, enforce_exclusive: bool) {
        let Ok(sessions) = self.mpris.all_sessions().await else {
            return;
        };

        let current_set: HashSet<SessionId> = sessions.iter().filter(|s| self.mpris.allowed(&s.bus_name)).cloned().collect();
        let mut newly_added = Vec::new();

        {
            let mut st = self.state.lock().await;
            st.owner_to_session.clear();
            for s in &sessions {
                st.owner_to_session.insert(s.owner.clone(), s.clone());
                if current_set.contains(s) && !st.last_known_status.contains_key(s) {
                    newly_added.push(s.clone());
                }
            }
            st.last_known_status.retain(|k, _| current_set.contains(k));
            st.recently_auto_paused
                .retain(|k, _| current_set.contains(k));

            if let Some(sel) = &st.selected {
                if !current_set.contains(sel) {
                    st.selected = None;
                    st.selected_label = None;
                }
            }
            if let Some(last) = &st.last_played {
                if !current_set.contains(last) {
                    st.last_played = None;
                    st.last_played_label = None;
                }
            }
        }

        let mut newly_playing: Option<SessionId> = None;
        for s in newly_added {
            if let Some(ctrl) = self.mpris.get_controls(&s.bus_name).await {
                {
                    let mut st = self.state.lock().await;
                    st.last_known_status.insert(s.clone(), ctrl.status);
                }
                if enforce_exclusive
                    && ctrl.status == PlaybackStatus::Playing
                    && ctrl.is_controllable()
                {
                    newly_playing = Some(s);
                }
            }
        }

        if let Some(active) = newly_playing {
            self.remember_last_played(active.clone()).await;
            self.pause_other_sessions(&active).await;
        }

        self.publish_tray_state().await;
    }

    async fn handle_playback_status_changed(&self, owner: &str, current_status: PlaybackStatus) {
        let _permit = self.toggle_gate.acquire().await;
        let session = {
            let st = self.state.lock().await;
            st.owner_to_session.get(owner).cloned()
        };
        let session = match session {
            Some(s) => s,
            None => {
                // Unknown owner; resync first to discover newly registered players.
                self.sync_tracked_sessions(false).await;
                let st = self.state.lock().await;
                match st.owner_to_session.get(owner).cloned() {
                    Some(s) => s,
                    None => return,
                }
            }
        };

        if !self.mpris.allowed(&session.bus_name) { return; }
        let should_enforce = {
            let mut st = self.state.lock().await;
            let prev = st.last_known_status.insert(session.clone(), current_status);
            if prev == Some(PlaybackStatus::Playing) || current_status != PlaybackStatus::Playing {
                return;
            }
            if let Some(paused_at) = st.recently_auto_paused.get(&session) {
                if paused_at.elapsed() < AUTO_PAUSE_BOUNCE_GUARD {
                    return;
                }
            }
            st.recently_auto_paused.remove(&session);
            st.config.single_playback
        };

        if !self.mpris.can_control(&session.bus_name).await {
            return;
        }

        self.remember_last_played(session.clone()).await;
        if should_enforce {
            self.pause_other_sessions(&session).await;
        }
    }

    async fn pause_other_sessions(&self, active: &SessionId) {
        let single_playback = {
            let st = self.state.lock().await;
            st.config.single_playback
        };
        if !single_playback {
            return;
        }

        let Ok(sessions) = self.mpris.list_sessions().await else {
            return;
        };
        for other in sessions {
            if &other == active {
                continue;
            }
            if !self.mpris.is_playing(&other.bus_name).await
                || !self.mpris.can_control(&other.bus_name).await
            {
                continue;
            }
            {
                let mut st = self.state.lock().await;
                st.recently_auto_paused.insert(other.clone(), Instant::now());
            }
            let _ = self.mpris.pause(&other.bus_name).await;
        }
    }

    async fn remember_last_played(&self, session: SessionId) {
        let is_en = {
            let st = self.state.lock().await;
            st.config.language.is_english()
        };
        let label = self.mpris.get_short_label(&session.bus_name, is_en).await;
        {
            let mut st = self.state.lock().await;
            st.last_played = Some(session);
            st.last_played_label = Some(label);
        }
        self.publish_tray_state().await;
    }

    pub async fn handle_short_tap(&self, started: Instant) {
        let continuous_next = {
            let mut st = self.state.lock().await;
            let next = st.config.double_tap_next_source
                && st
                    .previous_tap_started
                    .is_some_and(|prev| started.saturating_duration_since(prev) <= CONTINUOUS_TAP_WINDOW);
            st.previous_tap_started = if st.config.double_tap_next_source {
                Some(started)
            } else {
                None
            };
            next
        };

        let _permit = self.toggle_gate.acquire().await;
        if continuous_next && self.try_switch_source_inner().await {
            return;
        }

        let (single_playback, selected, last_played, strings) = {
            let st = self.state.lock().await;
            (
                st.config.single_playback,
                st.selected.clone(),
                st.last_played.clone(),
                Strings::for_lang(st.config.language),
            )
        };

        if !single_playback {
            self.toggle_target_inner(selected, true, strings).await;
            return;
        }

        // 1. If any controllable session is currently playing, pause it cleanly.
        if let Some(active) = self.mpris.find_playing_session(selected.as_ref()).await {
            {
                let mut st = self.state.lock().await;
                st.last_tap_target = Some(active.clone());
                st.last_played = Some(active.clone());
            }
            if self.mpris.pause(&active.bus_name).await {
                self.remember_last_played(active).await;
                return;
            }
            notify::warn(self.mpris.connection(), strings.warn_cannot_toggle_selected()).await;
            return;
        }

        // 2. Nothing is playing: resume most recently active session, or pinned target.
        let mut resume_target: Option<SessionId> = None;
        if let Some(last) = last_played {
            if self.mpris.contains(&last).await && self.mpris.can_control(&last.bus_name).await {
                resume_target = Some(last);
            }
        }
        if resume_target.is_none() {
            if let Some(sel) = selected {
                if self.mpris.contains(&sel).await && self.mpris.can_control(&sel.bus_name).await {
                    resume_target = Some(sel);
                } else if !self.mpris.contains(&sel).await {
                    self.clear_selected_target().await;
                }
            }
        }

        if let Some(target) = resume_target {
            {
                let mut st = self.state.lock().await;
                st.last_tap_target = Some(target.clone());
                st.recently_auto_paused.remove(&target);
            }
            if self.mpris.toggle(&target.bus_name).await {
                self.remember_last_played(target.clone()).await;
                self.pause_other_sessions(&target).await;
                return;
            }
            notify::warn(self.mpris.connection(), strings.warn_cannot_toggle_selected()).await;
            return;
        }

        self.fallback_toggle_inner(strings).await;
    }

    pub async fn handle_next_source(&self) -> bool {
        let _permit = self.toggle_gate.acquire().await;
        self.try_switch_source_inner().await
    }

    async fn try_switch_source_inner(&self) -> bool {
        let Ok(sessions) = self.mpris.list_sessions().await else {
            return false;
        };
        if sessions.is_empty() {
            return false;
        }
        let (previous, single_playback, is_en) = {
            let st = self.state.lock().await;
            (
                st.last_tap_target.clone().or_else(|| st.selected.clone()),
                st.config.single_playback,
                st.config.language.is_english(),
            )
        };

        let start_idx = previous
            .as_ref()
            .and_then(|p| sessions.iter().position(|s| s == p))
            .map(|i| i as isize)
            .unwrap_or(-1);

        let len = sessions.len();
        for offset in 1..=len {
            let idx = ((start_idx + offset as isize).rem_euclid(len as isize)) as usize;
            let candidate = &sessions[idx];
            if previous.as_ref() == Some(candidate) {
                continue;
            }
            if !self.mpris.try_ensure_playing(&candidate.bus_name).await {
                continue;
            }
            let label = self.mpris.get_short_label(&candidate.bus_name, is_en).await;
            {
                let mut st = self.state.lock().await;
                st.last_tap_target = Some(candidate.clone());
                st.selected = Some(candidate.clone());
                st.last_played = Some(candidate.clone());
                st.selected_label = Some(label.clone());
                st.last_played_label = Some(label);
                st.recently_auto_paused.remove(candidate);
            }
            self.publish_tray_state().await;

            if single_playback {
                self.pause_other_sessions(candidate).await;
            } else if let Some(prev) = &previous {
                if self.mpris.contains(prev).await && self.mpris.is_playing(&prev.bus_name).await {
                    let _ = self.mpris.pause(&prev.bus_name).await;
                }
            }
            return true;
        }
        false
    }

    async fn toggle_target_inner(
        &self,
        target: Option<SessionId>,
        fallback_to_default: bool,
        strings: Strings,
    ) {
        if let Some(t) = target {
            {
                let mut st = self.state.lock().await;
                st.recently_auto_paused.remove(&t);
            }
            if self.mpris.contains(&t).await {
                if self.mpris.toggle(&t.bus_name).await {
                    let single_playback = {
                        let mut st = self.state.lock().await;
                        st.last_tap_target = Some(t.clone());
                        st.config.single_playback
                    };
                    if single_playback && self.mpris.is_playing(&t.bus_name).await {
                        self.pause_other_sessions(&t).await;
                    }
                    return;
                } else {
                    {
                        let mut st = self.state.lock().await;
                        st.last_tap_target = Some(t);
                    }
                    notify::warn(self.mpris.connection(), strings.warn_cannot_toggle_selected()).await;
                    return;
                }
            } else {
                let is_selected = {
                    let st = self.state.lock().await;
                    st.selected.as_ref() == Some(&t)
                };
                if is_selected {
                    self.clear_selected_target().await;
                }
            }
        }

        if fallback_to_default {
            self.fallback_toggle_inner(strings).await;
        } else {
            notify::warn(self.mpris.connection(), strings.warn_selected_closed()).await;
        }
    }

    async fn fallback_toggle_inner(&self, strings: Strings) {
        let Ok(sessions) = self.mpris.list_sessions().await else {
            notify::warn(self.mpris.connection(), strings.warn_toggle_failed()).await;
            return;
        };
        // Prefer any currently playing controllable session, else first controllable session.
        let mut fallback: Option<SessionId> = None;
        for s in &sessions {
            if let Some(ctrl) = self.mpris.get_controls(&s.bus_name).await {
                if ctrl.is_controllable() {
                    if ctrl.status == PlaybackStatus::Playing {
                        fallback = Some(s.clone());
                        break;
                    }
                    if fallback.is_none() {
                        fallback = Some(s.clone());
                    }
                }
            }
        }

        if let Some(target) = fallback {
            let double_tap = {
                let st = self.state.lock().await;
                st.config.double_tap_next_source
            };
            if double_tap {
                let mut st = self.state.lock().await;
                st.last_tap_target = Some(target.clone());
            }
            if self.mpris.toggle(&target.bus_name).await {
                self.remember_last_played(target).await;
                return;
            }
            notify::warn(self.mpris.connection(), strings.warn_toggle_failed()).await;
        } else {
            notify::warn(self.mpris.connection(), strings.warn_no_active_session()).await;
        }
    }

    pub async fn open_picker(&self) {
        let (request_id, style, language, is_en, playing_first, locked, last_played) = {
            let mut st = self.state.lock().await;
            st.previous_tap_started = None;
            st.picker_request_id = st.picker_request_id.wrapping_add(1);
            (
                st.picker_request_id,
                st.config.picker_style,
                st.config.language,
                st.config.language.is_english(),
                st.config.playing_first,
                st.selected.clone(),
                st.last_played.clone(),
            )
        };

        let preferred = locked.clone().or(last_played);

        // Try fetching choices quickly (up to 180ms) so the Wayland window opens directly
        // at its exact final size without a loading-size -> content-size resize flash.
        let fast_choices = tokio::time::timeout(
            Duration::from_millis(180),
            self.mpris.get_choices(is_en),
        )
        .await;

        let _permit = self.toggle_gate.acquire().await;
        if self.state.lock().await.picker_request_id != request_id {
            return;
        }
        match fast_choices {
            Ok(Ok(choices)) => {
                if let Some(sel) = &locked {
                    if let Some(found) = choices.iter().find(|c| &c.session == sel) {
                        {
                            let mut st = self.state.lock().await;
                            if st.selected.as_ref() == Some(sel) {
                                st.selected_label = Some(found.short_label());
                            }
                        }
                        self.publish_tray_state().await;
                    }
                }
                let _ = self.ui_tx.send(UiCommand::OpenPicker {
                    request_id,
                    style,
                    language,
                    locked,
                    initial_choices: Some(choices),
                    playing_first,
                    preferred,
                });
            }
            _ => {
                let _ = self.ui_tx.send(UiCommand::OpenPicker {
                    request_id,
                    style,
                    language,
                    locked,
                    initial_choices: None,
                    playing_first,
                    preferred,
                });
                let ctrl = self.clone();
                tokio::spawn(async move {
                    ctrl.populate_picker(request_id).await;
                });
            }
        }
    }

    pub async fn populate_picker(&self, request_id: u64) {
        let (is_en, playing_first, selected, last_played, strings) = {
            let st = self.state.lock().await;
            (
                st.config.language.is_english(),
                st.config.playing_first,
                st.selected.clone(),
                st.last_played.clone(),
                Strings::for_lang(st.config.language),
            )
        };

        match self.mpris.get_choices(is_en).await {
            Ok(choices) => {
                let preferred = selected.clone().or(last_played);
                // Refresh selected label if pinned session is still present
                if let Some(sel) = &selected {
                    if let Some(found) = choices.iter().find(|c| &c.session == sel) {
                        {
                            let mut st = self.state.lock().await;
                            if st.selected.as_ref() == Some(sel) {
                                st.selected_label = Some(found.short_label());
                            }
                        }
                        self.publish_tray_state().await;
                    }
                }
                let _ = self.ui_tx.send(UiCommand::PopulatePicker {
                    request_id,
                    choices,
                    playing_first,
                    preferred,
                    locked: selected,
                });
            }
            Err(_) => {
                let _ = self.ui_tx.send(UiCommand::PickerMessage {
                    request_id,
                    message: strings.read_sessions_error().to_string(),
                    loading: false,
                });
            }
        }
    }

    pub async fn confirm_choice(&self, choice: MediaChoice) {
        let _permit = self.toggle_gate.acquire().await;
        let (request_id, strings) = {
            let st = self.state.lock().await;
            (st.picker_request_id, Strings::for_lang(st.config.language))
        };

        if !self.mpris.contains(&choice.session).await {
            let _ = self.ui_tx.send(UiCommand::PickerMessage {
                request_id,
                message: strings.session_closed_refreshing().to_string(),
                loading: true,
            });
            self.populate_picker(request_id).await;
            return;
        }

        let short_label = choice.short_label();
        {
            let mut st = self.state.lock().await;
            st.selected = Some(choice.session.clone());
            st.selected_label = Some(short_label.clone());
            st.last_played = Some(choice.session.clone());
            st.last_played_label = Some(short_label);
        }
        self.publish_tray_state().await;
        let _ = self.ui_tx.send(UiCommand::ClosePicker);

        self.toggle_target_inner(Some(choice.session), false, strings)
            .await;
    }

    pub async fn clear_selected_target(&self) {
        {
            let mut st = self.state.lock().await;
            st.selected = None;
            st.selected_label = None;
        }
        self.publish_tray_state().await;
    }

    pub fn open_settings(&self) {
        let _ = self.ui_tx.send(UiCommand::OpenSettings);
    }

    pub fn settings_state(&self) -> TrayState {
        self.tray_tx.borrow().clone()
    }

    pub async fn set_excluded(&self, source: String, excluded: bool) {
        // Serialize rule changes with playback commands and incoming player signals.
        let _permit = self.toggle_gate.acquire().await;
        let saved = {
            let mut st = self.state.lock().await;
            let mut cfg = st.config.clone();
            cfg.blacklist.retain(|rule| !same_source(rule, &source));
            if excluded {
                cfg.blacklist.push(source_id(&source));
            }
            if cfg.save().is_ok() {
                self.mpris.set_blacklist(&cfg.blacklist);
                st.config = cfg;
                st.last_tap_target = None;
                st.previous_tap_started = None;
                st.picker_request_id = st.picker_request_id.wrapping_add(1);
                true
            } else { false }
        };
        if !saved {
            notify::warn(self.mpris.connection(), self.strings().await.warn_save_settings_failed()).await;
            return;
        }
        let _ = self.ui_tx.send(UiCommand::ClosePicker);
        self.sync_tracked_sessions(false).await;
    }

    pub async fn set_picker_style(&self, style: PickerStyle) {
        let save_res = {
            let mut st = self.state.lock().await;
            st.config.picker_style = style;
            st.config.save()
        };
        let _ = self.ui_tx.send(UiCommand::ApplyStyle(style));
        self.publish_tray_state().await;
        if save_res.is_err() {
            let strings = self.strings().await;
            notify::warn(self.mpris.connection(), strings.warn_save_settings_failed()).await;
        }
    }

    pub async fn cycle_picker_style(&self) -> PickerStyle {
        let next = {
            let st = self.state.lock().await;
            st.config.picker_style.next()
        };
        self.set_picker_style(next).await;
        next
    }

    pub async fn set_language(&self, lang: AppLanguage) {
        let save_res = {
            let mut st = self.state.lock().await;
            st.config.language = lang;
            st.config.save()
        };
        let _ = self.ui_tx.send(UiCommand::ApplyLanguage(lang));
        self.publish_tray_state().await;
        if save_res.is_err() {
            let strings = self.strings().await;
            notify::warn(self.mpris.connection(), strings.warn_save_settings_failed()).await;
        }
    }

    pub async fn toggle_single_playback(&self) {
        let save_res = {
            let mut st = self.state.lock().await;
            st.config.single_playback = !st.config.single_playback;
            st.config.save()
        };
        self.publish_tray_state().await;
        if save_res.is_err() {
            let strings = self.strings().await;
            notify::warn(self.mpris.connection(), strings.warn_save_settings_failed()).await;
        }
    }

    pub async fn toggle_double_tap_source(&self) {
        let save_res = {
            let mut st = self.state.lock().await;
            st.config.double_tap_next_source = !st.config.double_tap_next_source;
            st.previous_tap_started = None;
            st.last_tap_target = None;
            st.config.save()
        };
        self.publish_tray_state().await;
        if save_res.is_err() {
            let strings = self.strings().await;
            notify::warn(self.mpris.connection(), strings.warn_save_settings_failed()).await;
        }
    }

    pub async fn toggle_playing_first(&self) {
        let save_res = {
            let mut st = self.state.lock().await;
            st.config.playing_first = !st.config.playing_first;
            st.config.save()
        };
        self.publish_tray_state().await;
        if save_res.is_err() {
            let strings = self.strings().await;
            notify::warn(self.mpris.connection(), strings.warn_save_settings_failed()).await;
        }
    }

    pub async fn toggle_evdev(&self) {
        let (enabled, grab, save_res) = {
            let mut st = self.state.lock().await;
            st.config.evdev_enabled = !st.config.evdev_enabled;
            let enabled = st.config.evdev_enabled;
            let grab = st.config.evdev_grab;
            if !enabled {
                st.evdev_status = EvdevStatus::Disabled;
            }
            (enabled, grab, st.config.save())
        };
        let _ = self.evdev_cfg_tx.send((enabled, grab));
        self.publish_tray_state().await;
        if save_res.is_err() {
            let strings = self.strings().await;
            notify::warn(self.mpris.connection(), strings.warn_save_settings_failed()).await;
        }
    }

    pub async fn toggle_evdev_grab(&self) {
        let (enabled, grab, save_res) = {
            let mut st = self.state.lock().await;
            st.config.evdev_grab = !st.config.evdev_grab;
            let enabled = st.config.evdev_enabled;
            let grab = st.config.evdev_grab;
            (enabled, grab, st.config.save())
        };
        let _ = self.evdev_cfg_tx.send((enabled, grab));
        self.publish_tray_state().await;
        if save_res.is_err() {
            let strings = self.strings().await;
            notify::warn(self.mpris.connection(), strings.warn_save_settings_failed()).await;
        }
    }

    pub async fn set_evdev_status(&self, status: EvdevStatus) {
        let (changed, gnome_action) = {
            let mut st = self.state.lock().await;
            let changed = if st.evdev_status != status {
                st.evdev_status = status.clone();
                true
            } else {
                false
            };

            let should_unbind_gnome = st.config.auto_manage_gnome_keys
                && st.config.evdev_enabled
                && !st.config.evdev_grab
                && matches!(st.evdev_status, EvdevStatus::Active(_));

            let action = if should_unbind_gnome && !st.gnome_keys_unbound_by_us {
                st.gnome_keys_unbound_by_us = true;
                Some(true)
            } else if !should_unbind_gnome && st.gnome_keys_unbound_by_us {
                st.gnome_keys_unbound_by_us = false;
                Some(false)
            } else {
                None
            };
            (changed, action)
        };

        if let Some(unbind) = gnome_action {
            let _ = tokio::task::spawn_blocking(move || {
                if unbind {
                    evdev_setup::unbind_gnome_play_keys();
                } else {
                    evdev_setup::restore_gnome_play_keys();
                }
            })
            .await;
        }

        if changed {
            self.publish_tray_state().await;
        }
    }

    pub fn trigger_evdev_rescan(&self) {
        self.evdev_rescan.notify_one();
    }

    pub async fn setup_evdev_from_tray(&self) {
        let res = tokio::task::spawn_blocking(|| evdev_setup::install_udev_rule(true)).await;
        let strings = self.strings().await;
        match res {
            Ok(Ok(())) => {
                {
                    let mut st = self.state.lock().await;
                    if !st.config.evdev_enabled {
                        st.config.evdev_enabled = true;
                        let _ = st.config.save();
                        let _ = self.evdev_cfg_tx.send((true, st.config.evdev_grab));
                    }
                }
                self.evdev_rescan.notify_one();
                tokio::time::sleep(Duration::from_millis(500)).await;
                let status = {
                    let st = self.state.lock().await;
                    st.evdev_status.clone()
                };
                match status {
                    EvdevStatus::Active(n) => {
                        notify::warn(self.mpris.connection(), &strings.notify_evdev_ready(n)).await;
                    }
                    _ => {
                        notify::warn(
                            self.mpris.connection(),
                            strings.notify_evdev_setup_ok_pending(),
                        )
                        .await;
                    }
                }
            }
            Ok(Err(err)) => {
                notify::warn(
                    self.mpris.connection(),
                    &strings.notify_evdev_setup_failed(&err),
                )
                .await;
            }
            Err(e) => {
                notify::warn(
                    self.mpris.connection(),
                    &strings.notify_evdev_setup_failed(&e.to_string()),
                )
                .await;
            }
        }
    }

    pub fn cleanup_on_exit(&self) {
        if let Ok(mut st) = self.state.try_lock() {
            if st.gnome_keys_unbound_by_us {
                st.gnome_keys_unbound_by_us = false;
                evdev_setup::restore_gnome_play_keys();
            }
        }
    }

    pub async fn toggle_autostart(&self) {
        let currently = config::is_autostart_enabled();
        if config::set_autostart(!currently).is_err() {
            let strings = self.strings().await;
            notify::warn(self.mpris.connection(), strings.warn_save_startup_failed()).await;
        }
        self.publish_tray_state().await;
    }

    pub fn request_quit(&self) {
        let _ = self.ui_tx.send(UiCommand::Quit);
    }

    pub async fn status_snapshot(&self) -> StatusSnapshot {
        let st = self.state.lock().await;
        let evdev_status = match &st.evdev_status {
            EvdevStatus::Disabled => "disabled".to_string(),
            EvdevStatus::Active(n) => format!("active ({n} devices)"),
            EvdevStatus::NoPermission => "no-permission".to_string(),
            EvdevStatus::NoDevices => "no-devices".to_string(),
        };
        StatusSnapshot {
            blacklist: st.config.blacklist.clone(),
            pinned_bus: st.selected.as_ref().map(|s| s.bus_name.clone()),
            pinned_label: st.selected_label.clone(),
            last_played_label: st.last_played_label.clone(),
            picker_style: st.config.picker_style.id().to_string(),
            language: format!("{:?}", st.config.language),
            single_playback: st.config.single_playback,
            double_tap_next_source: st.config.double_tap_next_source,
            playing_first: st.config.playing_first,
            evdev_enabled: st.config.evdev_enabled,
            evdev_status,
            autostart: config::is_autostart_enabled(),
        }
    }

    async fn strings(&self) -> Strings {
        let st = self.state.lock().await;
        Strings::for_lang(st.config.language)
    }

    async fn publish_tray_state(&self) {
        let snapshot = {
            let st = self.state.lock().await;
            TrayState {
                sources: st.owner_to_session.values().map(|s| source_id(&s.bus_name)).collect(),
                locked: st.selected.is_some(),
                selected_label: st.selected_label.clone(),
                last_played_label: st.last_played_label.clone(),
                config: st.config.clone(),
                evdev_status: st.evdev_status.clone(),
                autostart: config::is_autostart_enabled(),
            }
        };
        self.tray_tx.send_replace(snapshot);
        let _ = self.ui_tx.send(UiCommand::RefreshSettings);
    }
}
