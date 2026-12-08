// Port of Xradio's hciattach_xradio.c (GPL-2.0-or-later).

use std::fmt::Display;
use std::fs;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::ble::cmd;

pub const FIRMWARE_LEN: usize = 319_920;
pub const FIRMWARE_SHA256: &str =
    "88d689db801445300a0c3435e07b113824e5f6d6ad9ec75e16e546cff450a7f6";
pub const CHUNK: usize = 1024;
pub const ACK_LEN: usize = 12;
pub const SLOW_BAUD: u32 = 115_200;
pub const FAST_BAUD: u32 = 1_500_000;

pub const OP_RESET: u16 = 0x0C03;
pub const OP_READ_ADDRESS: u16 = 0x1009;
pub const OP_SET_BAUD: u16 = 0xFC18;
pub const OP_SET_ADDRESS: u16 = 0xFC0A;

const TTY: &str = "/dev/ttyS1";
const RFKILL: &str = "/sys/class/rfkill";
const SLEEP_PROC: &str = "/proc/bluetooth/sleep";
const WLAN_ADDRESS: &str = "/sys/class/net/wlan0/address";
const BLUETOOTH: &str = "/sys/class/bluetooth";
const FIRMWARE: &str = "fw_xr829_bt.bin";
const HCI_WAIT: Duration = Duration::from_secs(5);
const HCI_POLL: Duration = Duration::from_millis(10);

const MAGIC: &[u8; 4] = b"BROM";
const FLAG_ERROR: u8 = 0x01;
const FLAG_ACK: u8 = 0x02;
const FLAG_CHECK: u8 = 0x04;
const CMD_SEQ_WRITE: u8 = 0x09;
const CMD_SET_UART: u8 = 0x10;
const CMD_SET_PC: u8 = 0x13;
const UART_MODE: u32 = 3 << 24;
const LOAD_ADDR: u32 = 0;
const JUMP_ADDR: u32 = 0;

const SYNC: u8 = 0x55;
const SYNC_WAIT: Duration = Duration::from_millis(20);
const SYNC_MISSES: u32 = 16;
const SYNC_ROUNDS: u32 = 6;
const POWER_OFF: Duration = Duration::from_millis(500);
const POWER_ON: Duration = Duration::from_millis(20);
const WAKE_SETTLE: Duration = Duration::from_millis(50);
const ACK_WAIT: Duration = Duration::from_millis(1000);
const ERROR_WAIT: Duration = Duration::from_millis(200);
const WRITE_WAIT: Duration = Duration::from_millis(1000);
const START_WAIT: Duration = Duration::from_millis(50);
const BAUD_SETTLE: Duration = Duration::from_millis(100);
const EVENT_WAIT: Duration = Duration::from_millis(1000);
const RESET_TRIES: u32 = 3;

const H4_EVENT: u8 = 0x04;
const EVT_CMD_COMPLETE: u8 = 0x0E;
const EVT_CMD_STATUS: u8 = 0x0F;
const ADDRESS_PARAMS: [u8; 3] = [0x02, 0x00, 0x06];

const N_HCI: libc::c_int = 15;
const HCI_UART_H4: libc::c_ulong = 0;
const HCIUARTSETPROTO: u32 = 0x4004_55C8;
const HCIUARTGETDEVICE: u32 = 0x8004_55CA;

const AF_BLUETOOTH: libc::c_int = 31;
const BTPROTO_HCI: libc::c_int = 1;
const HCIDEVUP: u32 = 0x4004_48C9;

pub fn sum16(data: &[u8]) -> u16 {
    let mut pairs = data.chunks_exact(2);
    let mut sum = 0u16;
    for pair in &mut pairs {
        sum = sum.wrapping_add(u16::from_le_bytes([pair[0], pair[1]]));
    }
    if let [last] = pairs.remainder() {
        sum = sum.wrapping_add(u16::from(*last));
    }
    sum
}

fn packet(cmd: u8, fields: &[(u32, usize)]) -> Vec<u8> {
    let len = 1 + fields.iter().map(|f| f.1).sum::<usize>() as u32;
    let mut out = Vec::with_capacity(ACK_LEN + len as usize);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&[FLAG_CHECK, 0, 0, 0]);
    out.extend_from_slice(&len.to_le_bytes());
    out.push(cmd);
    for &(value, width) in fields {
        out.extend_from_slice(&value.to_le_bytes()[..width]);
    }
    let check = !sum16(&out);
    out[6..8].copy_from_slice(&check.to_be_bytes());
    out[8..12].copy_from_slice(&len.to_be_bytes());
    let mut at = ACK_LEN + 1;
    for &(value, width) in fields {
        out[at..at + width].copy_from_slice(&value.to_be_bytes()[4 - width..]);
        at += width;
    }
    out
}

pub fn set_uart(baud: u32) -> Vec<u8> {
    packet(CMD_SET_UART, &[(baud | UART_MODE, 4)])
}

pub fn set_pc(pc: u32) -> Vec<u8> {
    packet(CMD_SET_PC, &[(pc, 4)])
}

pub fn seq_write(addr: u32, data: &[u8]) -> Vec<u8> {
    packet(
        CMD_SEQ_WRITE,
        &[
            (addr, 4),
            (data.len() as u32, 4),
            (u32::from(!sum16(data)), 2),
        ],
    )
}

pub fn chunks(firmware: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    firmware
        .chunks(CHUNK)
        .enumerate()
        .map(|(i, chunk)| (LOAD_ADDR + (i * CHUNK) as u32, chunk))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ack {
    Ok,
    Error,
}

pub fn parse_ack(header: &[u8]) -> Result<Ack, String> {
    if header.len() != ACK_LEN || &header[..4] != MAGIC {
        return Err(format!("not a boot ROM reply: {}", hex(header)));
    }
    let flags = header[4];
    if flags & FLAG_ERROR != 0 {
        return Ok(Ack::Error);
    }
    if flags & FLAG_ACK == 0 {
        return Err(format!("boot ROM reply without an ack: {}", hex(header)));
    }
    if header[8..12] != [0; 4] {
        return Err(format!("boot ROM reply with a payload: {}", hex(header)));
    }
    if flags & FLAG_CHECK != 0 {
        let mut host = [0u8; ACK_LEN];
        host.copy_from_slice(header);
        host.swap(6, 7);
        if sum16(&host) != 0xFFFF {
            return Err(format!("boot ROM reply checksum wrong: {}", hex(header)));
        }
    }
    Ok(Ack::Ok)
}

pub fn rom_error(code: u8) -> &'static str {
    match code {
        1 => "unknown command",
        2 => "timeout",
        3 => "checksum",
        4 => "invalid",
        5 => "no memory",
        _ => "unknown error",
    }
}

pub fn sync_answered(reply: &[u8]) -> bool {
    reply.ends_with(b"OK") || reply.ends_with(b"KO")
}

fn command(opcode: u16, params: &[u8]) -> Vec<u8> {
    cmd((opcode >> 10) as u8, opcode & 0x03FF, params)
}

pub fn hci_reset() -> Vec<u8> {
    command(OP_RESET, &[])
}

pub fn hci_set_baud(baud: u32) -> Vec<u8> {
    command(OP_SET_BAUD, &baud.to_le_bytes())
}

pub fn hci_set_address(address: [u8; 6]) -> Vec<u8> {
    let mut params = ADDRESS_PARAMS.to_vec();
    params.extend(address.iter().rev());
    command(OP_SET_ADDRESS, &params)
}

pub fn hci_read_address() -> Vec<u8> {
    command(OP_READ_ADDRESS, &[])
}

pub fn reply(event: &[u8], opcode: u16) -> Option<&[u8]> {
    let [lo, hi] = opcode.to_le_bytes();
    match event {
        [EVT_CMD_COMPLETE, len, _, l, h, ret @ ..]
            if [*l, *h] == [lo, hi] && ret.len() + 3 == *len as usize && !ret.is_empty() =>
        {
            Some(ret)
        }
        [EVT_CMD_STATUS, 4, status, _, l, h] if [*l, *h] == [lo, hi] && *status != 0 => {
            Some(std::slice::from_ref(status))
        }
        _ => None,
    }
}

pub fn address_reply(ret: &[u8]) -> Option<[u8; 6]> {
    let [0, a, b, c, d, e, f] = ret else {
        return None;
    };
    Some([*f, *e, *d, *c, *b, *a])
}

pub fn parse_mac(text: &str) -> Option<[u8; 6]> {
    let mut out = [0u8; 6];
    let mut parts = text.trim().split(':');
    for byte in &mut out {
        let part = parts.next()?;
        if part.len() != 2 {
            return None;
        }
        *byte = u8::from_str_radix(part, 16).ok()?;
    }
    parts.next().is_none().then_some(out)
}

pub fn address_from_mac(mac: [u8; 6]) -> [u8; 6] {
    let mut out = mac;
    out[0] = (out[0] | 0x02) & !0x01;
    out[5] = out[5].wrapping_add(2);
    if out[3] == 0x9E && out[4] == 0x8B && out[5] < 0x40 {
        out[5] |= 0x40;
    }
    out
}

pub fn address_text(address: [u8; 6]) -> String {
    address
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

pub fn check_firmware(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() != FIRMWARE_LEN {
        return Err(format!(
            "the Bluetooth firmware is {} bytes, not the {FIRMWARE_LEN} of TrimUI's fw_xr829_bt.bin",
            bytes.len()
        ));
    }
    let digest = hex(&Sha256::digest(bytes));
    if digest != FIRMWARE_SHA256 {
        return Err(format!(
            "the Bluetooth firmware is not TrimUI's fw_xr829_bt.bin: sha256 {digest}, expected {FIRMWARE_SHA256}"
        ));
    }
    Ok(())
}

pub fn read_firmware(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    check_firmware(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn os(what: impl Display) -> String {
    format!("{what}: {}", io::Error::last_os_error())
}

pub struct Paths<'a> {
    pub tty: &'a Path,
    pub rfkill: &'a Path,
    pub sleep: &'a Path,
    pub wlan_address: &'a Path,
}

impl Paths<'static> {
    pub fn brick() -> Self {
        Paths {
            tty: Path::new(TTY),
            rfkill: Path::new(RFKILL),
            sleep: Path::new(SLEEP_PROC),
            wlan_address: Path::new(WLAN_ADDRESS),
        }
    }
}

pub struct Ready {
    tty: Tty,
    address: [u8; 6],
}

impl Ready {
    pub fn address(&self) -> [u8; 6] {
        self.address
    }
}

pub struct Attached {
    _tty: OwnedFd,
    hci: u16,
    address: [u8; 6],
}

impl Attached {
    pub fn hci(&self) -> u16 {
        self.hci
    }

    pub fn address(&self) -> [u8; 6] {
        self.address
    }
}

struct Steps<'a> {
    start: Instant,
    log: &'a mut dyn FnMut(String),
}

impl Steps<'_> {
    fn say(&mut self, what: impl Display) {
        let ms = self.start.elapsed().as_millis();
        (self.log)(format!("{ms} ms: {what}"));
    }
}

struct Rfkill {
    dir: PathBuf,
}

impl Rfkill {
    fn find(root: &Path) -> Result<Rfkill, String> {
        let entries = fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))?;
        let mut found: Vec<(u32, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name();
                let id = name.to_str()?.strip_prefix("rfkill")?.parse().ok()?;
                let dir = entry.path();
                let kind = fs::read_to_string(dir.join("type")).ok()?;
                let label = fs::read_to_string(dir.join("name")).unwrap_or_default();
                (kind.trim() == "bluetooth" && !label.starts_with("hci")).then_some((id, dir))
            })
            .collect();
        found.sort();
        let (_, dir) = found
            .into_iter()
            .next()
            .ok_or_else(|| format!("no bluetooth rfkill in {}", root.display()))?;
        Ok(Rfkill { dir })
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.dir.join(file))
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|e| format!("({e})"))
    }

    fn describe(&self) -> String {
        format!(
            "{} ({}): state {}, soft {}, hard {}",
            self.dir.display(),
            self.read("name"),
            self.read("state"),
            self.read("soft"),
            self.read("hard")
        )
    }

    fn power(&self, on: bool) -> Result<(), String> {
        let path = self.dir.join("state");
        fs::write(&path, if on { "1" } else { "0" }).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn cycle(&self) -> Result<(), String> {
        self.power(false)?;
        sleep(POWER_OFF);
        self.power(true)?;
        sleep(POWER_ON);
        Ok(())
    }
}

fn sleep_node(dir: &Path, name: &str, value: &str) -> String {
    let path = dir.join(name);
    if !path.exists() {
        return format!("{} absent, skipped", path.display());
    }
    match fs::write(&path, value) {
        Ok(()) => format!("{} = {value}", path.display()),
        Err(e) => format!("{}: {e}, going on", path.display()),
    }
}

fn termios_speed(baud: u32) -> Result<libc::speed_t, String> {
    match baud {
        SLOW_BAUD => Ok(libc::B115200),
        FAST_BAUD => Ok(libc::B1500000),
        _ => Err(format!("no termios speed for {baud}")),
    }
}

struct Tty {
    fd: OwnedFd,
    name: String,
}

impl Tty {
    fn open(path: &Path) -> Result<Tty, String> {
        let name = path.display().to_string();
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
            .open(path)
            .map_err(|e| format!("{name}: {e}"))?;
        let tty = Tty {
            fd: file.into(),
            name,
        };
        tty.flush();
        let mut t = tty.termios()?;
        unsafe { libc::cfmakeraw(&mut t) };
        t.c_cflag |= libc::CS8 | libc::CREAD | libc::CLOCAL;
        t.c_cflag &= !(libc::PARENB | libc::PARODD | libc::CSTOPB | libc::CRTSCTS);
        t.c_cc[libc::VMIN] = 0;
        t.c_cc[libc::VTIME] = 0;
        tty.apply(&t)?;
        tty.speed(SLOW_BAUD)?;
        tty.flush();
        Ok(tty)
    }

    fn raw(&self) -> libc::c_int {
        self.fd.as_raw_fd()
    }

    fn termios(&self) -> Result<libc::termios, String> {
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(self.raw(), &mut t) } < 0 {
            return Err(os(format!("tcgetattr {}", self.name)));
        }
        Ok(t)
    }

    fn apply(&self, t: &libc::termios) -> Result<(), String> {
        if unsafe { libc::tcsetattr(self.raw(), libc::TCSANOW, t) } < 0 {
            return Err(os(format!("tcsetattr {}", self.name)));
        }
        Ok(())
    }

    fn speed(&self, baud: u32) -> Result<(), String> {
        let speed = termios_speed(baud)?;
        let mut t = self.termios()?;
        unsafe {
            libc::cfsetispeed(&mut t, speed);
            libc::cfsetospeed(&mut t, speed);
        }
        self.apply(&t)
    }

    fn flow(&self) -> Result<(), String> {
        let mut t = self.termios()?;
        t.c_cflag |= libc::CRTSCTS;
        self.apply(&t)?;
        self.flush();
        Ok(())
    }

    fn flush(&self) {
        unsafe { libc::tcflush(self.raw(), libc::TCIOFLUSH) };
    }

    fn flush_input(&self) {
        unsafe { libc::tcflush(self.raw(), libc::TCIFLUSH) };
    }

    fn wait(&self, events: libc::c_short, end: Instant) -> Result<bool, String> {
        let left = end.saturating_duration_since(Instant::now());
        let ms = left.as_micros().div_ceil(1000) as libc::c_int;
        let mut pfd = libc::pollfd {
            fd: self.raw(),
            events,
            revents: 0,
        };
        let n = unsafe { libc::poll(&mut pfd, 1, ms) };
        if n < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                return Ok(Instant::now() < end);
            }
            return Err(format!("poll {}: {e}", self.name));
        }
        Ok(n > 0)
    }

    fn write_all(&self, mut bytes: &[u8]) -> Result<(), String> {
        let end = Instant::now() + WRITE_WAIT;
        while !bytes.is_empty() {
            let n = unsafe { libc::write(self.raw(), bytes.as_ptr().cast(), bytes.len()) };
            if n > 0 {
                bytes = &bytes[n as usize..];
                continue;
            }
            if n < 0 {
                let e = io::Error::last_os_error();
                if !matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) {
                    return Err(format!("write {}: {e}", self.name));
                }
            }
            if !self.wait(libc::POLLOUT, end)? {
                return Err(format!("write {}: timed out", self.name));
            }
        }
        Ok(())
    }

    fn read_until(&self, buf: &mut [u8], end: Instant) -> Result<usize, String> {
        let mut got = 0;
        while got < buf.len() {
            let n =
                unsafe { libc::read(self.raw(), buf[got..].as_mut_ptr().cast(), buf.len() - got) };
            if n > 0 {
                got += n as usize;
                continue;
            }
            if n < 0 {
                let e = io::Error::last_os_error();
                if !matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) {
                    return Err(format!("read {}: {e}", self.name));
                }
            }
            if !self.wait(libc::POLLIN, end)? {
                break;
            }
        }
        Ok(got)
    }

    fn attach_h4(&self) -> Result<u16, String> {
        let fd = self.raw();
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK) } < 0 {
            return Err(os(format!("fcntl {}", self.name)));
        }
        let ldisc: libc::c_int = N_HCI;
        if unsafe { libc::ioctl(fd, libc::TIOCSETD, &ldisc as *const libc::c_int) } < 0 {
            return Err(os("TIOCSETD N_HCI"));
        }
        if unsafe { libc::ioctl(fd, HCIUARTSETPROTO as _, HCI_UART_H4) } < 0 {
            return Err(os("HCIUARTSETPROTO H4"));
        }
        let index = unsafe { libc::ioctl(fd, HCIUARTGETDEVICE as _, 0 as libc::c_ulong) };
        if index < 0 {
            return Err(os("HCIUARTGETDEVICE"));
        }
        Ok(index as u16)
    }
}

fn sync(tty: &Tty, power: Option<&Rfkill>, steps: &mut Steps) -> Result<u32, String> {
    let rounds = if power.is_some() { SYNC_ROUNDS } else { 1 };
    let mut tries = 0;
    for round in 1..=rounds {
        for _ in 0..SYNC_MISSES {
            tries += 1;
            tty.write_all(&[SYNC])?;
            sleep(SYNC_WAIT);
            let mut reply = [0u8; 2];
            let mut got = tty.read_until(&mut reply, Instant::now())?;
            if got == 1 {
                got += tty.read_until(&mut reply[1..], Instant::now() + SYNC_WAIT)?;
            }
            if sync_answered(&reply[..got]) {
                return Ok(tries);
            }
        }
        if let Some(rfkill) = power.filter(|_| round < rounds) {
            steps.say(format!(
                "boot ROM silent after {tries} tries, power cycle {round}"
            ));
            rfkill.cycle()?;
        }
    }
    Err(format!("boot ROM never answered the sync ({tries} tries)"))
}

fn rom(tty: &Tty, bytes: &[u8], fresh: bool) -> Result<(), String> {
    if fresh {
        tty.flush();
    }
    tty.write_all(bytes)?;
    let mut header = [0u8; ACK_LEN];
    let got = tty.read_until(&mut header, Instant::now() + ACK_WAIT)?;
    if got < ACK_LEN {
        return Err(format!(
            "boot ROM answered {got} of {ACK_LEN} bytes: {}",
            hex(&header[..got])
        ));
    }
    match parse_ack(&header)? {
        Ack::Ok => Ok(()),
        Ack::Error => {
            let mut code = [0u8];
            if tty.read_until(&mut code, Instant::now() + ERROR_WAIT)? == 1 {
                Err(format!(
                    "boot ROM error {}: {}",
                    code[0],
                    rom_error(code[0])
                ))
            } else {
                Err("boot ROM error with no code".into())
            }
        }
    }
}

fn read_event(tty: &Tty, end: Instant) -> Result<Vec<u8>, String> {
    let mut skipped = 0;
    loop {
        let mut kind = [0u8];
        if tty.read_until(&mut kind, end)? == 0 {
            return Err(format!("no event (skipped {skipped} bytes)"));
        }
        if kind[0] == H4_EVENT {
            break;
        }
        skipped += 1;
    }
    let mut head = [0u8; 2];
    if tty.read_until(&mut head, end)? < 2 {
        return Err("event cut short".into());
    }
    let mut event = head.to_vec();
    event.resize(2 + head[1] as usize, 0);
    if tty.read_until(&mut event[2..], end)? < head[1] as usize {
        return Err(format!("event cut short: {}", hex(&event)));
    }
    Ok(event)
}

fn hci(tty: &Tty, packet: &[u8], what: &str, steps: &mut Steps) -> Result<Vec<u8>, String> {
    let opcode = u16::from_le_bytes([packet[1], packet[2]]);
    tty.write_all(packet)?;
    let end = Instant::now() + EVENT_WAIT;
    loop {
        let event = read_event(tty, end).map_err(|e| format!("{what}: {e}"))?;
        let Some(ret) = reply(&event, opcode) else {
            steps.say(format!("{what}: passed over event {}", hex(&event)));
            continue;
        };
        return match ret[0] {
            0 => Ok(ret.to_vec()),
            status => Err(format!("{what}: status {status:#04x}")),
        };
    }
}

fn reset(tty: &Tty, steps: &mut Steps) -> Result<u32, String> {
    let mut last = String::new();
    for attempt in 1..=RESET_TRIES {
        if attempt > 1 {
            tty.flush_input();
        }
        match hci(tty, &hci_reset(), "HCI Reset", steps) {
            Ok(_) => return Ok(attempt),
            Err(e) => {
                steps.say(format!("{e} (try {attempt})"));
                last = e;
            }
        }
    }
    Err(last)
}

pub fn prepare(paths: &Paths, image: &[u8], log: &mut impl FnMut(String)) -> Result<Ready, String> {
    let mut steps = Steps {
        start: Instant::now(),
        log,
    };
    bring_up(paths, image, &mut steps)
}

fn bring_up(paths: &Paths, image: &[u8], steps: &mut Steps) -> Result<Ready, String> {
    let mac = fs::read_to_string(paths.wlan_address)
        .ok()
        .and_then(|text| parse_mac(&text))
        .ok_or_else(|| {
            format!(
                "no address in {}: Wi-Fi must be up first",
                paths.wlan_address.display()
            )
        })?;
    let address = address_from_mac(mac);
    steps.say(format!(
        "wlan0 {}, Bluetooth address {}",
        address_text(mac),
        address_text(address)
    ));
    let rfkill = Rfkill::find(paths.rfkill)?;
    steps.say(rfkill.describe());

    let tty = Tty::open(paths.tty)?;
    steps.say(format!(
        "{} open at {SLOW_BAUD} 8N1, no flow control",
        tty.name
    ));
    rfkill.cycle()?;
    steps.say("rfkill off 500 ms, on 20 ms");
    steps.say(sleep_node(paths.sleep, "btwake", "1"));
    steps.say(sleep_node(paths.sleep, "lpm", "0"));
    sleep(WAKE_SETTLE);

    let tries = sync(&tty, Some(&rfkill), steps)?;
    steps.say(format!(
        "boot ROM answered at {SLOW_BAUD} after {tries} tries"
    ));
    rom(&tty, &set_uart(FAST_BAUD), true).map_err(|e| format!("speed change: {e}"))?;
    tty.speed(FAST_BAUD)?;
    let tries = sync(&tty, None, steps).map_err(|e| format!("at {FAST_BAUD}: {e}"))?;
    steps.say(format!(
        "boot ROM answered at {FAST_BAUD} after {tries} tries"
    ));

    let upload = Instant::now();
    let mut count = 0;
    for (addr, chunk) in chunks(image) {
        rom(&tty, &seq_write(addr, chunk), true)
            .and_then(|()| rom(&tty, chunk, false))
            .map_err(|e| format!("firmware chunk at {addr:#x}: {e}"))?;
        count += 1;
    }
    steps.say(format!(
        "firmware uploaded: {count} chunks in {} ms",
        upload.elapsed().as_millis()
    ));
    rom(&tty, &set_pc(JUMP_ADDR), true).map_err(|e| format!("firmware start: {e}"))?;
    steps.say("firmware started");

    sleep(START_WAIT);
    tty.speed(SLOW_BAUD)?;
    sleep(BAUD_SETTLE);
    tty.flow()?;
    sleep(BAUD_SETTLE);
    steps.say(format!("host at {SLOW_BAUD} with RTS/CTS"));

    let attempt = reset(&tty, steps)?;
    steps.say(format!("HCI Reset answered (try {attempt})"));
    hci(&tty, &hci_set_baud(FAST_BAUD), "vendor baud 0xFC18", steps)?;
    tty.speed(FAST_BAUD)?;
    sleep(BAUD_SETTLE);
    steps.say(format!("controller and host at {FAST_BAUD}"));
    hci(
        &tty,
        &hci_set_address(address),
        "vendor address 0xFC0A",
        steps,
    )?;
    steps.say(format!("address {} written", address_text(address)));
    let attempt = reset(&tty, steps)?;
    steps.say(format!("HCI Reset answered (try {attempt})"));
    let ret = hci(&tty, &hci_read_address(), "Read BD_ADDR", steps)?;
    let read =
        address_reply(&ret).ok_or_else(|| format!("Read BD_ADDR: odd reply {}", hex(&ret)))?;
    if read != address {
        return Err(format!(
            "controller reports {} after {} was written",
            address_text(read),
            address_text(address)
        ));
    }
    steps.say(format!(
        "controller address {} confirmed",
        address_text(read)
    ));
    Ok(Ready { tty, address })
}

pub fn attach(firmware: &Path, log: &mut impl FnMut(String)) -> Result<Attached, String> {
    let image = read_firmware(firmware)?;
    attach_image(firmware, &image, log)
}

fn attach_image(
    firmware: &Path,
    image: &[u8],
    log: &mut dyn FnMut(String),
) -> Result<Attached, String> {
    let mut steps = Steps {
        start: Instant::now(),
        log,
    };
    steps.say(format!(
        "{}: {} bytes, sha256 matches",
        firmware.display(),
        image.len()
    ));
    let ready = bring_up(&Paths::brick(), image, &mut steps)?;
    let index = ready.tty.attach_h4()?;
    steps.say(format!("N_HCI with H4 on {}: hci{index}", ready.tty.name));
    Ok(Attached {
        _tty: ready.tty.fd,
        hci: index,
        address: ready.address,
    })
}

pub fn wait_for(node: &Path, present: bool, limit: Duration) -> Option<Duration> {
    let start = Instant::now();
    while node.exists() != present {
        if start.elapsed() >= limit {
            return None;
        }
        sleep(HCI_POLL);
    }
    Some(start.elapsed())
}

pub fn hci_up(index: u16) -> Result<bool, String> {
    let raw = unsafe {
        libc::socket(
            AF_BLUETOOTH,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            BTPROTO_HCI,
        )
    };
    if raw < 0 {
        return Err(os("socket"));
    }
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    if unsafe { libc::ioctl(fd.as_raw_fd(), HCIDEVUP as _, index as libc::c_ulong) } >= 0 {
        return Ok(false);
    }
    let e = io::Error::last_os_error();
    if e.raw_os_error() == Some(libc::EALREADY) {
        return Ok(true);
    }
    Err(format!("HCIDEVUP hci{index}: {e}"))
}

enum Power {
    Off,
    Touched,
    On(Attached),
}

static POWER: Mutex<Power> = Mutex::new(Power::Off);

pub fn firmware_in(root: &Path) -> PathBuf {
    let shipped = root.join("System").join(FIRMWARE);
    if shipped.exists() {
        return shipped;
    }
    root.join("BIOS").join(FIRMWARE)
}

fn firmware_path() -> PathBuf {
    let root = std::env::var_os("SLOT_ROOT").unwrap_or_else(|| "/mnt/sdcard".into());
    firmware_in(Path::new(&root))
}

pub fn firmware() -> Result<(), String> {
    read_firmware(&firmware_path()).map(|_| ())
}

pub fn power(on: bool) -> Result<(), String> {
    let mut power = POWER.lock().unwrap_or_else(|e| e.into_inner());
    let done = if on {
        up(&firmware_path(), &mut power)
    } else {
        down(&mut power)
    };
    if let Err(e) = &done {
        eprintln!("slot: bt: {e}");
    }
    done
}

fn up(firmware: &Path, power: &mut Power) -> Result<(), String> {
    let start = Instant::now();
    let index = match power {
        Power::On(attached) => attached.hci(),
        Power::Off | Power::Touched => {
            let image = read_firmware(firmware)?;
            *power = Power::Touched;
            let mut log = |line: String| eprintln!("slot: bt: {line}");
            let attached = attach_image(firmware, &image, &mut log)?;
            let index = attached.hci();
            *power = Power::On(attached);
            index
        }
    };
    let node = Path::new(BLUETOOTH).join(format!("hci{index}"));
    wait_for(&node, true, HCI_WAIT)
        .ok_or_else(|| format!("{} absent after {} s", node.display(), HCI_WAIT.as_secs()))?;
    let was_up = hci_up(index)?;
    eprintln!(
        "slot: bt: hci{index} up in {} ms{}",
        start.elapsed().as_millis(),
        if was_up { ", already up" } else { "" }
    );
    Ok(())
}

fn down(power: &mut Power) -> Result<(), String> {
    match std::mem::replace(power, Power::Off) {
        Power::Off => return Ok(()),
        Power::Touched => {}
        Power::On(attached) => drop(attached),
    }
    let rfkill = Rfkill::find(Path::new(RFKILL))?;
    rfkill.power(false)?;
    eprintln!("slot: bt: off, {}", rfkill.describe());
    Ok(())
}
