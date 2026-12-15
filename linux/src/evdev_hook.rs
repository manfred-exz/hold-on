use crate::controller::{Controller, EvdevStatus};
use evdev::uinput::VirtualDeviceBuilder;
use evdev::{AttributeSet, Device, InputEventKind, Key};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, mpsc, watch};

const HOLD_DURATION: Duration = Duration::from_millis(500);
const CROSS_DEVICE_DEDUP: Duration = Duration::from_millis(50);
const RESCAN_INTERVAL: Duration = Duration::from_secs(5);
const VIRTUAL_DEVICE_NAME: &str = "HoldOn Virtual Keyboard";

#[derive(Debug)]
enum RawKeyEvent {
    Down { dev: PathBuf, ts: Instant },
    Up { dev: PathBuf },
}

struct DeviceTask {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Drop for DeviceTask {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

pub fn spawn_evdev_listener(
    controller: Controller,
    mut cfg_rx: watch::Receiver<(bool, bool)>,
    rescan_notify: Arc<Notify>,
) {
    tokio::spawn(async move {
        let (raw_tx, mut raw_rx) = mpsc::unbounded_channel::<RawKeyEvent>();

        // Hold-detection state machine task
        let hold_ctrl = controller.clone();
        tokio::spawn(async move {
            let mut key_down = false;
            let mut active_dev: Option<PathBuf> = None;
            let mut long_pressed = false;
            let mut press_started = Instant::now();
            let mut last_event_dev: Option<PathBuf> = None;
            let mut last_up_at: Option<Instant> = None;
            let hold_timer = tokio::time::sleep(Duration::from_secs(86400));
            tokio::pin!(hold_timer);
            let mut timer_armed = false;

            loop {
                tokio::select! {
                    Some(ev) = raw_rx.recv() => {
                        match ev {
                            RawKeyEvent::Down { dev, ts } => {
                                // Deduplicate mirrored events from virtual/composite input devices
                                if !key_down {
                                    let is_cross_dup = last_up_at.is_some_and(|t| t.elapsed() < CROSS_DEVICE_DEDUP)
                                        && last_event_dev.as_ref() != Some(&dev);
                                    if is_cross_dup {
                                        continue;
                                    }
                                    key_down = true;
                                    active_dev = Some(dev);
                                    long_pressed = false;
                                    press_started = ts;
                                    hold_timer.as_mut().reset(tokio::time::Instant::now() + HOLD_DURATION);
                                    timer_armed = true;
                                }
                            }
                            RawKeyEvent::Up { dev } => {
                                if key_down && active_dev.as_ref() == Some(&dev) {
                                    key_down = false;
                                    active_dev = None;
                                    timer_armed = false;
                                    last_up_at = Some(Instant::now());
                                    last_event_dev = Some(dev);
                                    if !long_pressed {
                                        if press_started.elapsed() >= HOLD_DURATION {
                                            hold_ctrl.open_picker().await;
                                        } else {
                                            hold_ctrl.handle_short_tap(press_started).await;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    _ = &mut hold_timer, if timer_armed => {
                        timer_armed = false;
                        if key_down && !long_pressed {
                            long_pressed = true;
                            hold_ctrl.open_picker().await;
                        }
                    }
                    else => break,
                }
            }
        });

        let mut active_devices: HashMap<PathBuf, DeviceTask> = HashMap::new();
        let mut current_cfg = *cfg_rx.borrow_and_update();

        loop {
            if !current_cfg.0 {
                active_devices.clear();
                controller.set_evdev_status(EvdevStatus::Disabled).await;
                if cfg_rx.changed().await.is_err() {
                    break;
                }
                current_cfg = *cfg_rx.borrow_and_update();
                continue;
            }

            let grab = current_cfg.1;
            let status = scan_and_attach_devices(&mut active_devices, grab, &raw_tx);
            controller.set_evdev_status(status).await;

            tokio::select! {
                res = cfg_rx.changed() => {
                    if res.is_err() {
                        break;
                    }
                    let next_cfg = *cfg_rx.borrow_and_update();
                    if next_cfg != current_cfg {
                        // Drop existing readers so grab mode change takes effect cleanly.
                        active_devices.clear();
                        current_cfg = next_cfg;
                    }
                }
                _ = rescan_notify.notified() => {
                    // Immediate rescan requested (e.g. after one-click udev rule installation).
                }
                _ = tokio::time::sleep(RESCAN_INTERVAL) => {}
            }
        }

        active_devices.clear();
    });
}

fn scan_and_attach_devices(
    active: &mut HashMap<PathBuf, DeviceTask>,
    grab: bool,
    raw_tx: &mpsc::UnboundedSender<RawKeyEvent>,
) -> EvdevStatus {
    // Prune finished reader threads (disconnected devices).
    active.retain(|_, task| {
        task.handle
            .as_ref()
            .is_some_and(|h| !h.is_finished())
    });

    let Ok(entries) = fs::read_dir("/dev/input") else {
        return EvdevStatus::NoDevices;
    };

    let mut event_paths = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if name.starts_with("event") {
                event_paths.push(path);
            }
        }
    }

    let existing_paths: HashSet<PathBuf> = event_paths.iter().cloned().collect();
    active.retain(|p, _| existing_paths.contains(p));

    let mut permission_denied = 0usize;
    let mut opened_any = 0usize;

    for path in event_paths {
        if active.contains_key(&path) {
            opened_any += 1;
            continue;
        }
        match Device::open(&path) {
            Ok(dev) => {
                opened_any += 1;
                if dev.name() == Some(VIRTUAL_DEVICE_NAME) {
                    continue;
                }
                let supports_play_pause = dev
                    .supported_keys()
                    .is_some_and(|keys| keys.contains(Key::KEY_PLAYPAUSE) || keys.contains(Key::KEY_PLAYCD));
                if !supports_play_pause {
                    continue;
                }

                let stop = Arc::new(AtomicBool::new(false));
                let stop_clone = stop.clone();
                let tx = raw_tx.clone();
                let path_for_thread = path.clone();
                let handle = std::thread::Builder::new()
                    .name(format!(
                        "holdon-evdev-{}",
                        path_for_thread
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("dev")
                    ))
                    .spawn(move || {
                        run_device_reader(dev, path_for_thread, grab, stop_clone, tx);
                    })
                    .ok();

                if let Some(h) = handle {
                    active.insert(
                        path,
                        DeviceTask {
                            stop,
                            handle: Some(h),
                        },
                    );
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                permission_denied += 1;
            }
            Err(_) => {}
        }
    }

    if !active.is_empty() {
        EvdevStatus::Active(active.len())
    } else if opened_any == 0 && permission_denied > 0 {
        EvdevStatus::NoPermission
    } else {
        EvdevStatus::NoDevices
    }
}

fn run_device_reader(
    mut dev: Device,
    dev_path: PathBuf,
    grab: bool,
    stop: Arc<AtomicBool>,
    tx: mpsc::UnboundedSender<RawKeyEvent>,
) {
    let mut virtual_kbd = if grab {
        try_setup_grab_and_uinput(&mut dev)
    } else {
        None
    };

    let fd = dev.as_raw_fd();
    let mut pollfd = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };

    while !stop.load(Ordering::Relaxed) {
        let rc = unsafe { libc::poll(&mut pollfd as *mut libc::pollfd, 1, 250) };
        if rc < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if rc == 0 {
            continue;
        }
        if (pollfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
            break;
        }

        let events = match dev.fetch_events() {
            Ok(iter) => iter.collect::<Vec<_>>(),
            Err(_) => break,
        };

        let mut forward_batch = Vec::new();
        for ev in events {
            if let InputEventKind::Key(Key::KEY_PLAYPAUSE | Key::KEY_PLAYCD) = ev.kind() {
                match ev.value() {
                    1 => {
                        let _ = tx.send(RawKeyEvent::Down {
                            dev: dev_path.clone(),
                            ts: Instant::now(),
                        });
                    }
                    0 => {
                        let _ = tx.send(RawKeyEvent::Up {
                            dev: dev_path.clone(),
                        });
                    }
                    _ => {} // Ignore key auto-repeat (value == 2)
                }
                // Swallow KEY_PLAYPAUSE when in grab mode
                continue;
            }

            if virtual_kbd.is_some() {
                forward_batch.push(ev);
            }
        }

        if let Some(ref mut vdev) = virtual_kbd {
            if !forward_batch.is_empty() {
                let _ = vdev.emit(&forward_batch);
            }
        }
    }

    if virtual_kbd.is_some() {
        let _ = dev.ungrab();
    }
}

fn try_setup_grab_and_uinput(dev: &mut Device) -> Option<evdev::uinput::VirtualDevice> {
    let keys = dev.supported_keys()?;
    let mut key_set = AttributeSet::<Key>::new();
    for k in keys.iter() {
        key_set.insert(k);
    }

    let vdev = VirtualDeviceBuilder::new()
        .ok()?
        .name(VIRTUAL_DEVICE_NAME)
        .with_keys(&key_set)
        .ok()?
        .build()
        .ok()?;

    if dev.grab().is_err() {
        return None;
    }
    Some(vdev)
}
