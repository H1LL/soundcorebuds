//! soundcore P41i (model 3937) wire protocol.
//!
//! Frame: `dir[5] cmd[2] total_len:u16le body checksum`, where `dir` is
//! `08 EE 00 00 00` towards the earbuds and `09 FF 00 00 xx` from them, and the
//! checksum is the low byte of the sum of everything before it.
//! Layouts were confirmed against a real P41i on firmware 01.37.

pub type Cmd = [u8; 2];

pub const CMD_STATE: Cmd = [0x01, 0x01];
pub const CMD_TWS: Cmd = [0x01, 0x02];
pub const CMD_BATTERY: Cmd = [0x01, 0x03];
pub const CMD_CHARGING: Cmd = [0x01, 0x04];
pub const CMD_SOUND_MODES: Cmd = [0x06, 0x01];
pub const CMD_SCENE: Cmd = [0x12, 0x01];
pub const CMD_SET_TOUCH_TONE: Cmd = [0x01, 0x83];
pub const CMD_SET_SOUND_MODES: Cmd = [0x06, 0x81];
pub const CMD_SET_SCENE: Cmd = [0x12, 0x81];

const HEADER_OUT: [u8; 5] = [0x08, 0xEE, 0x00, 0x00, 0x00];
const HEADER_IN: [u8; 4] = [0x09, 0xFF, 0x00, 0x00];
const OVERHEAD: usize = 10;
const MAX_FRAME: usize = 1024;

/// The earbuds report charge in five steps, so 1 step is 20%.
const BATTERY_STEPS: u8 = 5;

const OFF_CASE_BATTERY: usize = 37;
const OFF_SOUND_MODES: usize = 119;
const OFF_TOUCH_TONE: usize = 134;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AncMode {
    Anc,
    Transparency,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AncLevel {
    High = 1,
    Mid = 2,
    Low = 3,
    Adaptive = 4,
}

/// What the "scene" setting is doing. The earbuds allow one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    Off = 0,
    Game = 1,
    Movie = 2,
}

impl Scene {
    pub fn from_wire(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Scene::Off),
            1 => Some(Scene::Game),
            2 => Some(Scene::Movie),
            _ => None,
        }
    }
}

/// The seven sound-mode bytes, kept verbatim so that fields this add-on does
/// not control (wind noise, sensitivity, scene) go back exactly as they came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundModes(pub [u8; 7]);

impl SoundModes {
    pub fn parse(body: &[u8]) -> Option<Self> {
        let raw: [u8; 7] = body.get(..7)?.try_into().ok()?;
        (raw[0] <= 2).then_some(Self(raw))
    }

    pub fn mode(&self) -> AncMode {
        match self.0[0] {
            0 => AncMode::Anc,
            1 => AncMode::Transparency,
            _ => AncMode::Off,
        }
    }

    pub fn level(&self) -> AncLevel {
        if self.0[3] != 0 {
            return AncLevel::Adaptive;
        }
        match self.0[1] >> 4 {
            0..=2 => AncLevel::Low,
            3 => AncLevel::Mid,
            _ => AncLevel::High,
        }
    }
}

/// A requested noise-control change. `level` is `None` to keep the level the
/// earbuds already have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundTarget {
    pub mode: AncMode,
    pub level: Option<AncLevel>,
}

impl SoundTarget {
    /// Next single-field change on the way from `cur` to the target, or `None`
    /// when it is reached. The firmware silently drops a packet that changes
    /// several fields at once, and only stores a level while in manual ANC.
    pub fn next_step(&self, cur: SoundModes) -> Option<SoundModes> {
        let mut next = cur.0;
        let wire_mode = match self.mode {
            AncMode::Anc => 0,
            AncMode::Transparency => 1,
            AncMode::Off => 2,
        };
        if cur.0[0] != wire_mode {
            next[0] = wire_mode;
            return Some(SoundModes(next));
        }
        if self.mode != AncMode::Anc {
            return None;
        }
        let manual = match self.level? {
            AncLevel::Adaptive => {
                next[3] = 1;
                return (cur.0[3] != 1).then_some(SoundModes(next));
            }
            AncLevel::High => 5,
            AncLevel::Mid => 3,
            AncLevel::Low => 1,
        };
        if cur.0[3] != 0 {
            next[3] = 0;
            return Some(SoundModes(next));
        }
        next[1] = (manual << 4) | (cur.0[1] & 0x0F);
        (next != cur.0).then_some(SoundModes(next))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Battery {
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceState {
    pub battery: Battery,
    pub charging_left: bool,
    pub charging_right: bool,
    pub sound_modes: Option<SoundModes>,
    pub touch_tone: Option<bool>,
}

fn percent(raw: u8) -> Option<u8> {
    (raw <= BATTERY_STEPS).then(|| raw * (100 / BATTERY_STEPS))
}

/// Which earbuds are reachable: the host side always is, the other one only
/// while the pair is linked. An absent earbud keeps reporting a stale charge.
pub fn parse_tws(body: &[u8]) -> Option<(bool, bool)> {
    let (host, linked) = (*body.first()?, *body.get(1)? == 1);
    Some((linked || host == 0, linked || host == 1))
}

pub fn parse_state(body: &[u8]) -> Option<DeviceState> {
    if body.len() <= OFF_CASE_BATTERY {
        return None;
    }
    let (has_left, has_right) = parse_tws(body)?;
    Some(DeviceState {
        battery: Battery {
            left: percent(body[2]).filter(|_| has_left),
            right: percent(body[3]).filter(|_| has_right),
            case: percent(body[OFF_CASE_BATTERY]),
        },
        charging_left: body[4] == 1,
        charging_right: body[5] == 1,
        sound_modes: body.get(OFF_SOUND_MODES..).and_then(SoundModes::parse),
        touch_tone: match body.get(OFF_TOUCH_TONE) {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        },
    })
}

pub fn build_packet(cmd: Cmd, body: &[u8]) -> Vec<u8> {
    let total = OVERHEAD + body.len();
    let mut pkt = Vec::with_capacity(total);
    pkt.extend_from_slice(&HEADER_OUT);
    pkt.extend_from_slice(&cmd);
    pkt.extend_from_slice(&(total as u16).to_le_bytes());
    pkt.extend_from_slice(body);
    pkt.push(checksum(&pkt));
    pkt
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |sum, b| sum.wrapping_add(*b))
}

/// Takes the next complete frame off the front of `buf`, skipping anything that
/// is not one. Returns `None` when more bytes are needed.
pub fn take_frame(buf: &mut Vec<u8>) -> Option<(Cmd, Vec<u8>)> {
    loop {
        let n = HEADER_IN.len().min(buf.len());
        if buf[..n] != HEADER_IN[..n] {
            buf.remove(0);
            continue;
        }
        if buf.len() < OVERHEAD {
            return None;
        }
        let total = u16::from_le_bytes([buf[7], buf[8]]) as usize;
        if !(OVERHEAD..=MAX_FRAME).contains(&total) {
            buf.remove(0);
            continue;
        }
        if buf.len() < total {
            return None;
        }
        if checksum(&buf[..total - 1]) != buf[total - 1] {
            buf.remove(0);
            continue;
        }
        let frame: Vec<u8> = buf.drain(..total).collect();
        return Some(([frame[5], frame[6]], frame[9..total - 1].to_vec()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Captured from a P41i with only the right earbud in use; the address in
    /// the serial number is replaced and the checksum recomputed.
    fn captured_state() -> Vec<u8> {
        let hex = "01000505FF00FFFFFFFFFF30312E3337333933373030313132323333343435\
35302E302E33050300505A6E78787878787800FFFFFFFFFFFFFFFFFFFF0200997C969695877BA23C3C\
997C969695877BA23C3C6AEF912E00997C969695877BA23C3C997C969695877BA23C3C00000AF0F16366\
F5F64444330255000100FF0200000000FFFF01310101005A0001020101FFFFFFFFFFFFFFFFFFFF";
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    fn inbound(cmd: Cmd, body: &[u8]) -> Vec<u8> {
        let mut pkt = build_packet(cmd, body);
        pkt[..5].copy_from_slice(&[0x09, 0xFF, 0, 0, 1]);
        let last = pkt.len() - 1;
        pkt[last] = checksum(&pkt[..last]);
        pkt
    }

    #[test]
    fn request_matches_bytes_the_earbuds_answered() {
        assert_eq!(
            build_packet(CMD_STATE, &[]),
            [0x08, 0xEE, 0, 0, 0, 0x01, 0x01, 0x0A, 0x00, 0x02]
        );
    }

    #[test]
    fn parses_captured_state() {
        let body = captured_state();
        assert_eq!(body.len(), 153);
        let st = parse_state(&body).unwrap();
        assert_eq!(st.battery, Battery { left: None, right: Some(100), case: Some(100) });
        assert!(!st.charging_left && !st.charging_right);
        assert_eq!(st.sound_modes, Some(SoundModes([2, 0x55, 0, 1, 0, 0xFF, 2])));
        assert_eq!(st.touch_tone, Some(true));
    }

    #[test]
    fn linked_pair_reports_both_sides() {
        assert_eq!(parse_tws(&[1, 1]), Some((true, true)));
        assert_eq!(parse_tws(&[0, 0]), Some((true, false)));
        assert_eq!(parse_tws(&[1]), None);
    }

    #[test]
    fn short_or_odd_state_does_not_panic() {
        let body = captured_state();
        for n in 0..body.len() {
            let _ = parse_state(&body[..n]);
        }
        assert_eq!(percent(0xFF), None);
        assert_eq!(percent(1), Some(20));
    }

    #[test]
    fn frames_survive_noise_splits_and_bad_checksums() {
        let good = inbound(CMD_SCENE, &[1]);
        let mut bad = good.clone();
        *bad.last_mut().unwrap() ^= 0xFF;
        let mut buf = vec![0x00, 0x09, 0x12];
        buf.extend(bad);
        buf.extend(&good[..6]);
        assert_eq!(take_frame(&mut buf), None);
        buf.extend(&good[6..]);
        assert_eq!(take_frame(&mut buf), Some((CMD_SCENE, vec![1])));
        assert_eq!(take_frame(&mut buf), None);
    }

    #[test]
    fn target_changes_one_field_per_step() {
        let target = SoundTarget { mode: AncMode::Anc, level: Some(AncLevel::Mid) };
        let mut cur = SoundModes([2, 0x55, 0, 1, 0, 0xFF, 2]);
        let mut steps = 0;
        while let Some(next) = target.next_step(cur) {
            let changed = next.0.iter().zip(cur.0).filter(|(a, b)| **a != *b).count();
            assert_eq!(changed, 1);
            cur = next;
            steps += 1;
            assert!(steps < 5);
        }
        assert_eq!(cur.0, [0, 0x35, 0, 0, 0, 0xFF, 2]);
        assert_eq!((cur.mode(), cur.level()), (AncMode::Anc, AncLevel::Mid));
    }

    #[test]
    fn plain_mode_switch_keeps_the_level() {
        let cur = SoundModes([2, 0x55, 0, 1, 0, 0xFF, 2]);
        let target = SoundTarget { mode: AncMode::Anc, level: None };
        let next = target.next_step(cur).unwrap();
        assert_eq!(next.0, [0, 0x55, 0, 1, 0, 0xFF, 2]);
        assert_eq!(target.next_step(next), None);
    }
}
