use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Win32::Devices::Bluetooth::{BLUETOOTH_DEVICE_INFO, BluetoothGetDeviceInfo};
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinSock::{
    FD_SET, FIONBIO, INVALID_SOCKET, SO_ERROR, SO_RCVTIMEO, SO_SNDTIMEO, SOCK_STREAM, SOCKADDR,
    SOCKET, SOL_SOCKET, TIMEVAL, WSACleanup, WSADATA, WSAETIMEDOUT, WSAEWOULDBLOCK,
    WSAGetLastError, WSAStartup, closesocket, connect, getsockopt, ioctlsocket, recv, select,
    send, setsockopt, socket,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_VALUE_TYPE, RegCloseKey, RegEnumKeyW, RegOpenKeyExW,
    RegQueryValueExW,
};
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, PostMessageW};
use windows::core::{GUID, PCWSTR};

pub use crate::protocol::{AncLevel, AncMode, Scene};
use crate::protocol::{self as proto, SoundModes, SoundTarget};

pub const WM_APP_DATA_UPDATED: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 101;

const AF_BTH: i32 = 32;
const BTHPROTO_RFCOMM: i32 = 3;
const DEFAULT_NAME: &str = "soundcore P41i";

/// soundcore control service; the last four digits are the model number (3937).
/// Windows looks the RFCOMM channel up from it.
const CONTROL_SERVICE: GUID = GUID::from_u128(0x0cf12d31_fac3_4553_bd80_d6832e7b3937);

/// Short enough that a click is sent without a visible delay.
const RECV_TIMEOUT_MS: i32 = 150;
/// A sound-mode write shows up in readings only after about 0.2 s. Repeating it
/// before that makes the earbuds fall back to the old mode seconds later, so a
/// write is repeated only once it has clearly been lost.
const STEP_SETTLE: Duration = Duration::from_millis(1500);
/// How often a pending change is read back.
const READ_BACK_EVERY: Duration = Duration::from_millis(250);
/// When to give up on a change the earbuds do not answer.
const CHANGE_TIMEOUT: Duration = Duration::from_secs(12);
const MAX_SOUND_STEPS: u8 = 8;
/// Give up on a link that has not answered this many polls in a row.
const MAX_SILENT_POLLS: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedDevice {
    pub mac: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BudsState {
    pub connected: bool,
    pub battery_left: Option<u8>,
    pub battery_right: Option<u8>,
    pub battery_case: Option<u8>,
    pub charging_left: bool,
    pub charging_right: bool,
    pub anc_mode: AncMode,
    pub anc_level: AncLevel,
    pub scene: Scene,
    pub touch_tone: bool,
    pub device_name: String,
}

impl Default for BudsState {
    fn default() -> Self {
        Self {
            connected: false,
            battery_left: None,
            battery_right: None,
            battery_case: None,
            charging_left: false,
            charging_right: false,
            anc_mode: AncMode::Off,
            anc_level: AncLevel::High,
            scene: Scene::Off,
            touch_tone: false,
            device_name: DEFAULT_NAME.to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct BtConfig {
    pub device_mac: String,
    pub poll_interval_sec: u64,
}

/// Changes the user asked for that the worker has not sent yet. The newest
/// request of each kind wins, so quick clicking never builds a queue.
#[derive(Debug, Default)]
struct Requests {
    sound: Option<SoundTarget>,
    scene: Option<Scene>,
    touch_tone: Option<bool>,
}

struct Shared {
    state: RwLock<BudsState>,
    config: RwLock<BtConfig>,
    requests: Mutex<Requests>,
    stop: AtomicBool,
    wake: AtomicBool,
    reconnect: AtomicBool,
    notify_hwnd: Mutex<isize>,
}

pub struct BluetoothController {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl BluetoothController {
    pub fn new(config: BtConfig) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: RwLock::new(BudsState::default()),
                config: RwLock::new(config),
                requests: Mutex::new(Requests::default()),
                stop: AtomicBool::new(false),
                wake: AtomicBool::new(false),
                reconnect: AtomicBool::new(false),
                notify_hwnd: Mutex::new(0),
            }),
            worker: None,
        }
    }

    pub fn set_notify_hwnd(&self, hwnd: HWND) {
        if let Ok(mut guard) = self.shared.notify_hwnd.lock() {
            *guard = hwnd.0 as isize;
        }
    }

    pub fn snapshot(&self) -> BudsState {
        self.shared.state.read().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn trigger_sync(&self) {
        self.shared.wake.store(true, Ordering::SeqCst);
    }

    pub fn trigger_reconnect(&self) {
        self.shared.reconnect.store(true, Ordering::SeqCst);
        self.shared.wake.store(true, Ordering::SeqCst);
    }

    pub fn update_device_mac(&self, mac: String) {
        if let Ok(mut cfg) = self.shared.config.write() {
            cfg.device_mac = mac;
        }
        self.trigger_reconnect();
    }

    /// Queues a change and shows it straight away. Ignored while offline, so
    /// that an old click is not applied when the earbuds come back later.
    fn request(&self, show: impl FnOnce(&mut BudsState), queue: impl FnOnce(&mut Requests)) {
        {
            let Ok(mut st) = self.shared.state.write() else { return };
            if !st.connected {
                return;
            }
            let Ok(mut req) = self.shared.requests.lock() else { return };
            show(&mut st);
            queue(&mut req);
        }
        notify_ui(&self.shared.notify_hwnd);
    }

    pub fn request_anc(&self, mode: AncMode) {
        self.request(
            |st| st.anc_mode = mode,
            |req| req.sound = Some(SoundTarget { mode, level: None }),
        );
    }

    pub fn request_anc_level(&self, level: AncLevel) {
        self.request(
            |st| {
                st.anc_mode = AncMode::Anc;
                st.anc_level = level;
            },
            |req| req.sound = Some(SoundTarget { mode: AncMode::Anc, level: Some(level) }),
        );
    }

    pub fn cycle_anc(&self) {
        let next = match self.snapshot().anc_mode {
            AncMode::Anc => AncMode::Transparency,
            AncMode::Transparency => AncMode::Off,
            AncMode::Off => AncMode::Anc,
        };
        self.request_anc(next);
    }

    /// Turns `scene` on, or off again if it is the one already running.
    pub fn toggle_scene(&self, scene: Scene) {
        let next = if self.snapshot().scene == scene { Scene::Off } else { scene };
        self.request(|st| st.scene = next, |req| req.scene = Some(next));
    }

    pub fn toggle_touch_tone(&self) {
        let next = !self.snapshot().touch_tone;
        self.request(|st| st.touch_tone = next, |req| req.touch_tone = Some(next));
    }

    pub fn start(&mut self) {
        if self.worker.is_none() {
            let shared = Arc::clone(&self.shared);
            self.worker = Some(thread::spawn(move || worker_loop(&shared)));
        }
    }

    pub fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for BluetoothController {
    fn drop(&mut self) {
        self.stop();
    }
}

fn notify_ui(hwnd_slot: &Mutex<isize>) {
    if let Ok(guard) = hwnd_slot.lock() {
        let raw = *guard;
        if raw != 0 {
            let hwnd = HWND(raw as *mut c_void);
            unsafe {
                if IsWindow(hwnd).as_bool() {
                    let _ = PostMessageW(hwnd, WM_APP_DATA_UPDATED, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
}


fn worker_loop(shared: &Shared) {
    let mut wsa = WSADATA::default();
    if unsafe { WSAStartup(0x0202, &mut wsa) } != 0 {
        return;
    }
    while !shared.stop.load(Ordering::SeqCst) {
        shared.reconnect.store(false, Ordering::SeqCst);
        let (mac_cfg, poll_sec) = shared
            .config
            .read()
            .map(|c| (c.device_mac.clone(), c.poll_interval_sec.max(5)))
            .unwrap_or_else(|_| ("auto".to_string(), 30));

        if let Some((mac, name)) = pick_device(&mac_cfg)
            && let Some(link) = Link::open(mac)
        {
            if let Ok(mut req) = shared.requests.lock() {
                *req = Requests::default();
            }
            set_connected(shared, Some(name));
            Session::new(&link, shared, Duration::from_secs(poll_sec)).run();
        }
        set_connected(shared, None);
        sleep_interruptible(&shared.stop, &shared.wake, Duration::from_secs(3));
    }
    unsafe {
        let _ = WSACleanup();
    }
}

/// The configured device, or in automatic mode the first paired P41i that is in
/// use on this PC. Opening a socket to one that is not would page it over the
/// air every few seconds, and could pull it away from a phone.
fn pick_device(mac_cfg: &str) -> Option<([u8; 6], String)> {
    let auto = mac_cfg.is_empty() || mac_cfg.eq_ignore_ascii_case("auto");
    list_paired_buds()
        .into_iter()
        .filter(|d| auto || d.mac.eq_ignore_ascii_case(mac_cfg))
        .filter_map(|d| Some((parse_mac_string(&d.mac)?, d.name)))
        .find(|(mac, _)| is_linked_to_pc(*mac))
}

fn is_linked_to_pc(mac: [u8; 6]) -> bool {
    let mut info = BLUETOOTH_DEVICE_INFO {
        dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
        ..Default::default()
    };
    info.Address.Anonymous.ullLong = mac.iter().fold(0u64, |acc, b| (acc << 8) | *b as u64);
    unsafe {
        BluetoothGetDeviceInfo(HANDLE::default(), &mut info) == ERROR_SUCCESS.0
            && info.fConnected.as_bool()
    }
}

fn set_connected(shared: &Shared, name: Option<String>) {
    let changed = match shared.state.write() {
        Ok(mut st) => {
            let next = match name {
                Some(device_name) => BudsState { connected: true, device_name, ..Default::default() },
                // Old charge levels would look current, so they go too.
                None => BudsState { device_name: st.device_name.clone(), ..Default::default() },
            };
            let changed = *st != next;
            *st = next;
            changed
        }
        Err(_) => false,
    };
    if changed {
        notify_ui(&shared.notify_hwnd);
    }
}

struct Link(SOCKET);

impl Drop for Link {
    fn drop(&mut self) {
        unsafe {
            let _ = closesocket(self.0);
        }
    }
}

enum Received {
    Data(usize),
    Idle,
    Closed,
}

impl Link {
    fn open(mac: [u8; 6]) -> Option<Self> {
        let sock = unsafe { socket(AF_BTH, SOCK_STREAM, BTHPROTO_RFCOMM) }.ok()?;
        if sock == INVALID_SOCKET {
            return None;
        }
        let link = Self(sock);
        let sa = build_sockaddr_bth(mac);
        let mut non_blocking: u32 = 1;
        unsafe {
            let _ = ioctlsocket(sock, FIONBIO, &mut non_blocking);
            if connect(sock, sa.as_ptr() as *const SOCKADDR, sa.len() as i32) != 0
                && (WSAGetLastError() != WSAEWOULDBLOCK || !link.wait_connected())
            {
                return None;
            }
            non_blocking = 0;
            let _ = ioctlsocket(sock, FIONBIO, &mut non_blocking);
            let _ = setsockopt(sock, SOL_SOCKET, SO_RCVTIMEO, Some(&RECV_TIMEOUT_MS.to_ne_bytes()));
            let _ = setsockopt(sock, SOL_SOCKET, SO_SNDTIMEO, Some(&1500i32.to_ne_bytes()));
        }
        Some(link)
    }

    fn wait_connected(&self) -> bool {
        let mut writable = FD_SET { fd_count: 1, ..Default::default() };
        writable.fd_array[0] = self.0;
        let tv = TIMEVAL { tv_sec: 8, tv_usec: 0 };
        if unsafe { select(0, None, Some(&mut writable), None, Some(&tv)) } <= 0 {
            return false;
        }
        let mut err: i32 = 0;
        let mut len = std::mem::size_of::<i32>() as i32;
        let rc = unsafe {
            getsockopt(
                self.0,
                SOL_SOCKET,
                SO_ERROR,
                windows::core::PSTR(&mut err as *mut i32 as *mut u8),
                &mut len,
            )
        };
        rc == 0 && err == 0
    }

    fn send(&self, cmd: proto::Cmd, body: &[u8]) -> bool {
        let pkt = proto::build_packet(cmd, body);
        unsafe { send(self.0, &pkt, Default::default()) == pkt.len() as i32 }
    }

    fn recv(&self, buf: &mut [u8]) -> Received {
        match unsafe { recv(self.0, buf, Default::default()) } {
            n if n > 0 => Received::Data(n as usize),
            0 => Received::Closed,
            _ => match unsafe { WSAGetLastError() } {
                WSAETIMEDOUT | WSAEWOULDBLOCK => Received::Idle,
                _ => Received::Closed,
            },
        }
    }
}

/// One open connection to the earbuds. Only the worker thread touches it.
struct Session<'a> {
    link: &'a Link,
    shared: &'a Shared,
    poll_every: Duration,
    last_poll: Instant,
    silent_polls: u8,
    target: Option<SoundTarget>,
    target_set_at: Instant,
    /// The last write that no reading has confirmed yet.
    unconfirmed: Option<(SoundModes, Instant)>,
    steps_sent: u8,
    read_sent_at: Instant,
}

impl<'a> Session<'a> {
    fn new(link: &'a Link, shared: &'a Shared, poll_every: Duration) -> Self {
        Self {
            link,
            shared,
            poll_every,
            last_poll: Instant::now(),
            silent_polls: 0,
            target: None,
            target_set_at: Instant::now(),
            unconfirmed: None,
            steps_sent: 0,
            read_sent_at: Instant::now(),
        }
    }

    fn run(&mut self) {
        let mut rx: Vec<u8> = Vec::with_capacity(512);
        let mut chunk = [0u8; 1024];
        if !self.poll() {
            return;
        }
        while !self.shared.stop.load(Ordering::SeqCst)
            && !self.shared.reconnect.swap(false, Ordering::SeqCst)
        {
            let due = self.last_poll.elapsed() >= self.poll_every;
            if due && self.silent_polls >= MAX_SILENT_POLLS {
                return;
            }
            if (self.shared.wake.swap(false, Ordering::SeqCst) || due) && !self.poll() {
                return;
            }
            if !self.send_requests() {
                return;
            }
            match self.link.recv(&mut chunk) {
                Received::Data(n) => {
                    rx.extend_from_slice(&chunk[..n]);
                    self.silent_polls = 0;
                    while let Some((cmd, body)) = proto::take_frame(&mut rx) {
                        if !self.handle(cmd, &body) {
                            return;
                        }
                    }
                }
                Received::Idle => {
                    if self.target.is_some() && self.target_set_at.elapsed() > CHANGE_TIMEOUT {
                        self.target = None;
                    }
                    if self.target.is_some()
                        && self.read_sent_at.elapsed() >= READ_BACK_EVERY
                        && !self.read_sound_modes()
                    {
                        return;
                    }
                }
                Received::Closed => return,
            }
        }
    }

    fn poll(&mut self) -> bool {
        self.last_poll = Instant::now();
        self.silent_polls += 1;
        self.link.send(proto::CMD_STATE, &[]) && self.link.send(proto::CMD_SCENE, &[])
    }

    fn send_requests(&mut self) -> bool {
        let req = match self.shared.requests.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => return true,
        };
        if let Some(scene) = req.scene
            && !(self.link.send(proto::CMD_SET_SCENE, &[scene as u8])
                && self.link.send(proto::CMD_SCENE, &[]))
        {
            return false;
        }
        if let Some(on) = req.touch_tone
            && !(self.link.send(proto::CMD_SET_TOUCH_TONE, &[on as u8])
                && self.link.send(proto::CMD_STATE, &[]))
        {
            return false;
        }
        if let Some(target) = req.sound {
            self.target = Some(target);
            self.target_set_at = Instant::now();
            self.steps_sent = 0;
            return self.read_sound_modes();
        }
        true
    }

    fn read_sound_modes(&mut self) -> bool {
        self.read_sent_at = Instant::now();
        self.link.send(proto::CMD_SOUND_MODES, &[])
    }

    fn handle(&mut self, cmd: proto::Cmd, body: &[u8]) -> bool {
        match cmd {
            proto::CMD_STATE => {
                let Some(st) = proto::parse_state(body) else { return true };
                self.update(|ui| {
                    ui.battery_left = st.battery.left;
                    ui.battery_right = st.battery.right;
                    ui.battery_case = st.battery.case;
                    ui.charging_left = st.charging_left;
                    ui.charging_right = st.charging_right;
                    if let Some(on) = st.touch_tone {
                        ui.touch_tone = on;
                    }
                });
                match st.sound_modes {
                    Some(modes) => self.on_sound_modes(modes),
                    None => true,
                }
            }
            proto::CMD_SOUND_MODES => match SoundModes::parse(body) {
                Some(modes) => self.on_sound_modes(modes),
                None => true,
            },
            proto::CMD_SCENE => {
                if let Some(scene) = body.first().and_then(|b| Scene::from_wire(*b)) {
                    self.update(|ui| ui.scene = scene);
                }
                true
            }
            // Pushed when an earbud is taken out, put away or drops a step.
            // The full state is the one place that has all of it together.
            proto::CMD_TWS | proto::CMD_BATTERY | proto::CMD_CHARGING => {
                self.link.send(proto::CMD_STATE, &[])
            }
            _ => true,
        }
    }

    /// Every reading both moves a pending change one step on and, once there is
    /// none, becomes what the window shows.
    fn on_sound_modes(&mut self, modes: SoundModes) -> bool {
        if let Some((sent, at)) = self.unconfirmed {
            if modes != sent && at.elapsed() < STEP_SETTLE {
                return true;
            }
            self.unconfirmed = None;
        }
        if let Some(next) = self.target.and_then(|t| t.next_step(modes))
            && self.steps_sent < MAX_SOUND_STEPS
        {
            self.steps_sent += 1;
            self.unconfirmed = Some((next, Instant::now()));
            self.read_sent_at = Instant::now();
            return self.link.send(proto::CMD_SET_SOUND_MODES, &next.0);
        }
        self.target = None;
        self.update(|ui| {
            ui.anc_mode = modes.mode();
            ui.anc_level = modes.level();
        });
        true
    }

    fn update(&self, change: impl FnOnce(&mut BudsState)) {
        let changed = match self.shared.state.write() {
            Ok(mut st) => {
                let before = st.clone();
                change(&mut st);
                *st != before
            }
            Err(_) => false,
        };
        if changed {
            notify_ui(&self.shared.notify_hwnd);
        }
    }
}

fn sleep_interruptible(stop: &AtomicBool, wake: &AtomicBool, total: Duration) {
    let start = Instant::now();
    while start.elapsed() < total {
        if stop.load(Ordering::SeqCst) || wake.swap(false, Ordering::SeqCst) {
            return;
        }
        thread::sleep(Duration::from_millis(80));
    }
}


/// SOCKADDR_BTH is packed: family u16, address u64, service GUID, channel u32.
/// Channel 0 makes Windows resolve it from the service.
fn build_sockaddr_bth(mac: [u8; 6]) -> [u8; 30] {
    let mut sa = [0u8; 30];
    sa[0] = AF_BTH as u8;
    for i in 0..6 {
        sa[2 + i] = mac[5 - i];
    }
    sa[10..14].copy_from_slice(&CONTROL_SERVICE.data1.to_le_bytes());
    sa[14..16].copy_from_slice(&CONTROL_SERVICE.data2.to_le_bytes());
    sa[16..18].copy_from_slice(&CONTROL_SERVICE.data3.to_le_bytes());
    sa[18..26].copy_from_slice(&CONTROL_SERVICE.data4);
    sa
}

pub fn parse_mac_string(mac_str: &str) -> Option<[u8; 6]> {
    let clean: String = mac_str
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    if clean.len() != 12 {
        return None;
    }
    let mut out = [0u8; 6];
    for i in 0..6 {
        out[i] = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

pub fn list_paired_buds() -> Vec<PairedDevice> {
    let subkey: Vec<u16> = "SYSTEM\\CurrentControlSet\\Services\\BTHPORT\\Parameters\\Devices\0"
        .encode_utf16()
        .collect();
    let mut hkey = HKEY::default();
    if unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    } != ERROR_SUCCESS
    {
        return Vec::new();
    }

    let mut index = 0u32;
    let mut name_buf = [0u16; 256];
    let mut devices = Vec::new();
    let val_name: Vec<u16> = "Name\0".encode_utf16().collect();

    loop {
        if unsafe { RegEnumKeyW(hkey, index, Some(&mut name_buf)) } != ERROR_SUCCESS {
            break;
        }
        index += 1;

        let len = name_buf.iter().position(|&c| c == 0).unwrap_or(name_buf.len());
        let raw_mac = String::from_utf16_lossy(&name_buf[..len]);

        let mut dev_key = HKEY::default();
        if unsafe {
            RegOpenKeyExW(
                hkey,
                PCWSTR(name_buf.as_ptr()),
                0,
                KEY_READ,
                &mut dev_key,
            )
        } == ERROR_SUCCESS
        {
            let mut data = [0u8; 256];
            let mut data_len = data.len() as u32;
            let mut reg_type = REG_VALUE_TYPE(0);
            if unsafe {
                RegQueryValueExW(
                    dev_key,
                    PCWSTR(val_name.as_ptr()),
                    None,
                    Some(&mut reg_type),
                    Some(data.as_mut_ptr()),
                    Some(&mut data_len),
                )
            } == ERROR_SUCCESS
            {
                let nul_end = data[..data_len as usize]
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(data_len as usize);
                let friendly = String::from_utf8_lossy(&data[..nul_end]).trim().to_string();
                let lower = friendly.to_ascii_lowercase();
                if lower.contains("p41i")
                    && raw_mac.len() == 12
                {
                    let formatted = format!(
                        "{}:{}:{}:{}:{}:{}",
                        &raw_mac[0..2].to_ascii_uppercase(),
                        &raw_mac[2..4].to_ascii_uppercase(),
                        &raw_mac[4..6].to_ascii_uppercase(),
                        &raw_mac[6..8].to_ascii_uppercase(),
                        &raw_mac[8..10].to_ascii_uppercase(),
                        &raw_mac[10..12].to_ascii_uppercase(),
                    );
                    devices.push(PairedDevice {
                        mac: formatted,
                        name: friendly,
                    });
                }
            }
            unsafe {
                let _ = RegCloseKey(dev_key);
            }
        }
    }

    unsafe {
        let _ = RegCloseKey(hkey);
    }
    devices
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_parsing_works() {
        let want = Some([0x2C, 0xBE, 0xEE, 0xC1, 0xD9, 0x2B]);
        assert_eq!(parse_mac_string("2C:BE:EE:C1:D9:2B"), want);
        assert_eq!(parse_mac_string("2cbe-eec1-d92b"), want);
        assert_eq!(parse_mac_string("invalid"), None);
    }

    #[test]
    fn clicks_are_dropped_while_offline() {
        let bt = BluetoothController::new(BtConfig { device_mac: "auto".into(), poll_interval_sec: 30 });
        bt.request_anc(AncMode::Anc);
        assert_eq!(bt.snapshot(), BudsState::default());
        assert!(bt.shared.requests.lock().unwrap().sound.is_none());
    }

    /// Needs real earbuds: changes the sound settings, then puts them back.
    /// `cargo test --release live -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_round_trip() {
        fn wait(bt: &BluetoothController, what: &str, ok: impl Fn(&BudsState) -> bool) {
            let start = Instant::now();
            while !ok(&bt.snapshot()) {
                assert!(start.elapsed() < Duration::from_secs(10), "{what}: {:?}", bt.snapshot());
                thread::sleep(Duration::from_millis(20));
            }
        }
        // The window shows a request at once, so drop that and poll to prove
        // the earbuds really hold the value.
        fn confirm(bt: &BluetoothController, what: &str, ok: impl Fn(&BudsState) -> bool) {
            thread::sleep(Duration::from_millis(2500));
            bt.trigger_sync();
            thread::sleep(Duration::from_millis(1000));
            let st = bt.snapshot();
            println!("{what}: {st:?}");
            assert!(ok(&st), "{what}");
        }
        let mut bt = BluetoothController::new(BtConfig { device_mac: "auto".into(), poll_interval_sec: 30 });
        bt.start();
        wait(&bt, "connect", |s| s.connected && s.battery_case.is_some());
        thread::sleep(Duration::from_millis(800));
        let first = bt.snapshot();
        println!("start: {first:?}");

        for level in [AncLevel::Low, AncLevel::Mid, AncLevel::High, AncLevel::Adaptive] {
            bt.request_anc_level(level);
            confirm(&bt, "level", |s| s.anc_mode == AncMode::Anc && s.anc_level == level);
        }
        bt.request_anc(AncMode::Transparency);
        confirm(&bt, "transparency", |s| s.anc_mode == AncMode::Transparency);
        for scene in [Scene::Movie, Scene::Game] {
            bt.toggle_scene(scene);
            confirm(&bt, "scene", |s| s.scene == scene);
        }
        bt.toggle_touch_tone();
        confirm(&bt, "touch tone", |s| s.touch_tone != first.touch_tone);

        bt.toggle_touch_tone();
        if first.scene != Scene::Game {
            bt.toggle_scene(if first.scene == Scene::Off { Scene::Game } else { first.scene });
        }
        bt.request_anc_level(first.anc_level);
        thread::sleep(Duration::from_millis(2500));
        bt.request_anc(first.anc_mode);
        confirm(&bt, "restored", |s| {
            s.anc_mode == first.anc_mode && s.scene == first.scene && s.touch_tone == first.touch_tone
        });
    }
}
