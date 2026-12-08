#![cfg(feature = "brick")]

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::FromRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::thread::JoinHandle;

use slot::brick_bt::{
    address_from_mac, address_reply, address_text, check_firmware, chunks, firmware_in,
    hci_read_address, hci_reset, hci_set_address, hci_set_baud, parse_ack, parse_mac, prepare,
    read_firmware, reply, rom_error, seq_write, set_pc, set_uart, sum16, sync_answered, Ack, Paths,
    CHUNK, FAST_BAUD, FIRMWARE_LEN, OP_READ_ADDRESS, OP_RESET, OP_SET_ADDRESS, OP_SET_BAUD,
};

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn the_speed_change_matches_the_packet_logged_on_hardware() {
    assert_eq!(
        set_uart(FAST_BAUD),
        hex("42524f4d0400e96f00000005100316e360")
    );
}

#[test]
fn the_jump_to_the_firmware_matches_the_reference() {
    assert_eq!(set_pc(0), hex("42524f4d04006052000000051300000000"));
}

#[test]
fn a_chunk_header_carries_address_length_and_data_checksum() {
    let data: Vec<u8> = (0..8).collect();
    assert_eq!(
        seq_write(0, &data),
        hex("42524f4d040064670000000b090000000000000008eff3")
    );
    assert_eq!(
        seq_write(0x4E000, &[0xFF; 432]),
        hex("42524f4d0400d4750000000b090004e000000001b000d7")
    );
}

#[test]
fn the_checksum_sums_little_endian_halfwords_and_wraps() {
    assert_eq!(sum16(&[]), 0);
    assert_eq!(sum16(&[0x01, 0x02]), 0x0201);
    assert_eq!(sum16(&[0x01, 0x02, 0x03]), 0x0204);
    assert_eq!(sum16(&[0xFF, 0xFF, 0x02, 0x00]), 0x0001);
    for p in [set_uart(FAST_BAUD), set_pc(0x1234), seq_write(8, b"abc")] {
        let mut host = p.clone();
        host.swap(6, 7);
        let len = u32::from_be_bytes([p[8], p[9], p[10], p[11]]);
        host[8..12].copy_from_slice(&len.to_le_bytes());
        let fields: Vec<u8> = p[13..].to_vec();
        let mut native = host[..13].to_vec();
        for f in fields.chunks(4) {
            native.extend(f.iter().rev());
        }
        assert_eq!(sum16(&native), 0xFFFF, "{p:02x?}");
    }
}

#[test]
fn acks_logged_on_hardware_are_accepted() {
    for logged in [
        "42524f4d0200000000000000",
        "42524f4d0220000000000000",
        "42524f4d02a0000000000000",
        "42524f4d020c000000000000",
    ] {
        assert_eq!(parse_ack(&hex(logged)), Ok(Ack::Ok), "{logged}");
    }
}

#[test]
fn a_checked_ack_needs_its_checksum_right() {
    assert_eq!(parse_ack(&hex("42524f4d0600606800000000")), Ok(Ack::Ok));
    assert!(parse_ack(&hex("42524f4d0600606900000000")).is_err());
}

#[test]
fn an_error_flag_asks_for_the_error_byte() {
    assert_eq!(parse_ack(&hex("42524f4d0300000000000000")), Ok(Ack::Error));
    assert_eq!(rom_error(3), "checksum");
    assert_eq!(rom_error(1), "unknown command");
    assert_eq!(rom_error(9), "unknown error");
}

#[test]
fn a_reply_that_is_not_an_ack_is_refused() {
    assert!(parse_ack(&hex("4f4b4f4b0200000000000000")).is_err());
    assert!(parse_ack(&hex("42524f4d0000000000000000")).is_err());
    assert!(parse_ack(&hex("42524f4d0200000000000001")).is_err());
    assert!(parse_ack(&hex("42524f4d02000000000000")).is_err());
}

#[test]
fn the_sync_answer_is_ok_or_ko() {
    assert!(sync_answered(b"OK"));
    assert!(sync_answered(b"KO"));
    assert!(sync_answered(b"\x00OK"));
    assert!(!sync_answered(b"O"));
    assert!(!sync_answered(b""));
    assert!(!sync_answered(&[0, 0]));
    assert!(!sync_answered(b"OX"));
}

#[test]
fn the_real_firmware_size_makes_313_chunks() {
    let image = vec![0u8; FIRMWARE_LEN];
    let all: Vec<(u32, usize)> = chunks(&image).map(|(a, c)| (a, c.len())).collect();
    assert_eq!(all.len(), 313);
    assert_eq!(all[0], (0, CHUNK));
    assert_eq!(all[1], (1024, CHUNK));
    assert_eq!(all[311], (311 * 1024, CHUNK));
    assert_eq!(all[312], (312 * 1024, 432));
    assert_eq!(all.iter().map(|c| c.1).sum::<usize>(), FIRMWARE_LEN);
}

#[test]
fn hci_commands_match_the_source() {
    assert_eq!(hci_reset(), [0x01, 0x03, 0x0C, 0x00]);
    assert_eq!(
        hci_set_baud(FAST_BAUD),
        [0x01, 0x18, 0xFC, 0x04, 0x60, 0xE3, 0x16, 0x00]
    );
    assert_eq!(hci_read_address(), [0x01, 0x09, 0x10, 0x00]);
    assert_eq!(
        hci_set_address([0x02, 0x00, 0x00, 0xAA, 0xBB, 0x01]),
        [0x01, 0x0A, 0xFC, 0x09, 0x02, 0x00, 0x06, 0x01, 0xBB, 0xAA, 0x00, 0x00, 0x02]
    );
    for (packet, op) in [
        (hci_reset(), OP_RESET),
        (hci_set_baud(FAST_BAUD), OP_SET_BAUD),
        (hci_set_address([0; 6]), OP_SET_ADDRESS),
        (hci_read_address(), OP_READ_ADDRESS),
    ] {
        assert_eq!(u16::from_le_bytes([packet[1], packet[2]]), op);
    }
}

#[test]
fn a_command_complete_gives_its_return_parameters() {
    let reset = [0x0E, 0x04, 0x01, 0x03, 0x0C, 0x00];
    assert_eq!(reply(&reset, OP_RESET), Some(&[0x00][..]));
    assert_eq!(reply(&reset, OP_SET_BAUD), None);
    let read = [
        0x0E, 0x0A, 0x01, 0x09, 0x10, 0x00, 0x01, 0xBB, 0xAA, 0x00, 0x00, 0x02,
    ];
    let ret = reply(&read, OP_READ_ADDRESS).unwrap();
    assert_eq!(
        address_reply(ret),
        Some([0x02, 0x00, 0x00, 0xAA, 0xBB, 0x01])
    );
    assert_eq!(address_reply(&[0x0C, 1, 2, 3, 4, 5, 6]), None);
    assert_eq!(reply(&read[..11], OP_READ_ADDRESS), None);
}

#[test]
fn a_failed_command_status_is_a_reply() {
    let refused = [0x0F, 0x04, 0x01, 0x01, 0x18, 0xFC];
    assert_eq!(reply(&refused, OP_SET_BAUD), Some(&[0x01][..]));
    let pending = [0x0F, 0x04, 0x00, 0x01, 0x18, 0xFC];
    assert_eq!(reply(&pending, OP_SET_BAUD), None);
}

#[test]
fn the_address_is_wlan0_made_local_plus_two() {
    let wlan0 = parse_mac("dc:44:60:78:f9:c1\n").unwrap();
    assert_eq!(wlan0, [0xDC, 0x44, 0x60, 0x78, 0xF9, 0xC1]);
    let bt = address_from_mac(wlan0);
    assert_eq!(address_text(bt), "de:44:60:78:f9:c3");
    assert_ne!(bt, wlan0);
    assert_ne!(bt, parse_mac("dc:44:60:78:79:c2").unwrap());
    assert_eq!(address_from_mac([0xDE, 0x44, 0x60, 0x78, 0xF9, 0xC1]), bt);
    assert_eq!(
        address_text(address_from_mac([0x03, 0, 0, 0, 0, 0xFF])),
        "02:00:00:00:00:01"
    );
    assert_eq!(
        address_text(address_from_mac([0x12, 0x34, 0x56, 0x9E, 0x8B, 0x00])),
        "12:34:56:9e:8b:42"
    );
}

#[test]
fn a_mac_that_is_not_six_octets_is_refused() {
    assert_eq!(parse_mac(""), None);
    assert_eq!(parse_mac("dc:44:60:78:f9"), None);
    assert_eq!(parse_mac("dc:44:60:78:f9:c1:00"), None);
    assert_eq!(parse_mac("dc:44:60:78:f9:zz"), None);
    assert_eq!(parse_mac("dc:44:60:78:f9:c"), None);
}

#[test]
fn firmware_of_the_wrong_size_or_hash_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let short = d.path().join("short.bin");
    fs::write(&short, [0u8; 10]).unwrap();
    let e = read_firmware(&short).unwrap_err();
    assert!(e.contains("10 bytes") && e.contains("319920"), "{e}");

    let other = d.path().join("other.bin");
    fs::write(&other, vec![0u8; FIRMWARE_LEN]).unwrap();
    let e = read_firmware(&other).unwrap_err();
    assert!(e.contains("sha256"), "{e}");

    let e = read_firmware(&d.path().join("missing.bin")).unwrap_err();
    assert!(e.contains("missing.bin"), "{e}");

    assert!(check_firmware(&[]).is_err());
}

#[test]
fn the_shipped_firmware_is_used_before_one_in_bios() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let bios = root.join("BIOS/fw_xr829_bt.bin");
    let shipped = root.join("System/fw_xr829_bt.bin");
    assert_eq!(firmware_in(root), bios);
    fs::create_dir_all(root.join("BIOS")).unwrap();
    fs::write(&bios, b"x").unwrap();
    assert_eq!(firmware_in(root), bios);
    fs::create_dir_all(root.join("System")).unwrap();
    fs::write(&shipped, b"x").unwrap();
    assert_eq!(firmware_in(root), shipped);
}

#[test]
fn the_shipped_firmware_passes() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../card/System/fw_xr829_bt.bin");
    let image = read_firmware(&path).unwrap();
    let first = chunks(&image).next().unwrap();
    let last = chunks(&image).last().unwrap();
    assert_eq!(
        seq_write(first.0, first.1),
        hex("42524f4d0400af510000000b09000000000000040001b1")
    );
    assert_eq!(
        seq_write(last.0, last.1),
        hex("42524f4d0400cddb0000000b090004e000000001b09add")
    );
    let rig = Rig::new(Behaviour::default(), true);
    let (result, lines) = rig.run(&image);
    assert!(result.is_ok(), "{result:?}");
    assert!(
        logged(&lines, "firmware uploaded: 313 chunks"),
        "{lines:#?}"
    );
    assert_eq!(rig.finish().memory, image);
}

fn pty() -> (File, PathBuf) {
    let master = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY) };
    assert!(master >= 0, "{}", std::io::Error::last_os_error());
    let master_file = unsafe { File::from_raw_fd(master) };
    assert_eq!(unsafe { libc::grantpt(master) }, 0);
    assert_eq!(unsafe { libc::unlockpt(master) }, 0);
    let mut name = [0 as libc::c_char; 128];
    assert_eq!(
        unsafe { libc::ptsname_r(master, name.as_mut_ptr(), name.len()) },
        0
    );
    let path = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }
        .to_str()
        .unwrap()
        .into();
    (master_file, path)
}

fn native_sum(bytes: &[u8]) -> u16 {
    bytes.chunks(2).fold(0u16, |sum, pair| {
        let word = pair[0] as u16 | (*pair.get(1).unwrap_or(&0) as u16) << 8;
        sum.wrapping_add(word)
    })
}

#[derive(Default)]
struct Behaviour {
    silent_syncs: usize,
    fail_chunk: Option<u32>,
}

#[derive(Default, Debug)]
struct Seen {
    syncs: usize,
    speed: Option<u32>,
    memory: Vec<u8>,
    jumped_to: Option<u32>,
    hci: Vec<u16>,
    address: Option<[u8; 6]>,
}

const ACK: &[u8; 12] = b"BROM\x02\0\0\0\0\0\0\0";
const CHECKSUM_ERROR: &[u8; 13] = b"BROM\x01\0\0\0\0\0\0\0\x03";

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn rom_packet(m: &mut File, seen: &mut Seen, b: &Behaviour) -> std::io::Result<bool> {
    let mut header = [0u8; 12];
    header[0] = b'B';
    m.read_exact(&mut header[1..])?;
    assert_eq!(&header[..4], b"BROM");
    let len = be32(&header, 8) as usize;
    let mut payload = vec![0u8; len];
    m.read_exact(&mut payload)?;
    let mut native = header.to_vec();
    native.swap(6, 7);
    native[8..12].copy_from_slice(&(len as u32).to_le_bytes());
    native.push(payload[0]);
    for field in payload[1..].chunks(4) {
        native.extend(field.iter().rev());
    }
    assert_eq!(native_sum(&native), 0xFFFF, "packet checksum");
    match payload[0] {
        0x10 => {
            assert_eq!(be32(&payload, 1) >> 24, 3);
            seen.speed = Some(be32(&payload, 1) & 0x00FF_FFFF);
            m.write_all(ACK)?;
        }
        0x09 => {
            let addr = be32(&payload, 1);
            let dlen = be32(&payload, 5) as usize;
            let dcs = u16::from_be_bytes([payload[9], payload[10]]);
            m.write_all(ACK)?;
            let mut data = vec![0u8; dlen];
            m.read_exact(&mut data)?;
            if b.fail_chunk == Some(addr) {
                m.write_all(CHECKSUM_ERROR)?;
                return Ok(false);
            }
            assert_eq!(!native_sum(&data), dcs, "data checksum at {addr:#x}");
            let end = addr as usize + dlen;
            if seen.memory.len() < end {
                seen.memory.resize(end, 0);
            }
            seen.memory[addr as usize..end].copy_from_slice(&data);
            m.write_all(ACK)?;
        }
        0x13 => {
            seen.jumped_to = Some(be32(&payload, 1));
            m.write_all(ACK)?;
            return Ok(true);
        }
        other => panic!("unknown boot ROM command {other:#04x}"),
    }
    Ok(false)
}

fn hci_command(m: &mut File, seen: &mut Seen) -> std::io::Result<()> {
    let mut head = [0u8; 3];
    m.read_exact(&mut head)?;
    let op = u16::from_le_bytes([head[0], head[1]]);
    let mut params = vec![0u8; head[2] as usize];
    m.read_exact(&mut params)?;
    seen.hci.push(op);
    let ret = match op {
        0x0C03 => vec![0],
        0xFC18 => {
            assert_eq!(params, 1_500_000u32.to_le_bytes());
            vec![0]
        }
        0xFC0A => {
            assert_eq!(params[..3], [0x02, 0x00, 0x06]);
            let mut a = [0u8; 6];
            for (i, byte) in a.iter_mut().enumerate() {
                *byte = params[8 - i];
            }
            seen.address = Some(a);
            vec![0]
        }
        0x1009 => {
            let mut r = vec![0];
            r.extend(seen.address.unwrap_or_default().iter().rev());
            r
        }
        _ => vec![0x01],
    };
    let mut event = vec![0x04, 0x0E, (3 + ret.len()) as u8, 0x01, head[0], head[1]];
    event.extend(ret);
    m.write_all(&event)
}

fn run_chip(m: &mut File, b: &Behaviour, seen: &mut Seen) -> std::io::Result<()> {
    let mut started = false;
    loop {
        let mut one = [0u8];
        m.read_exact(&mut one)?;
        match (started, one[0]) {
            (false, 0x55) => {
                seen.syncs += 1;
                if seen.syncs > b.silent_syncs {
                    m.write_all(b"OK")?;
                }
            }
            (false, b'B') => started = rom_packet(m, seen, b)?,
            (true, 0x01) => hci_command(m, seen)?,
            _ => {}
        }
    }
}

fn fake_chip(mut master: File, behaviour: Behaviour) -> JoinHandle<Seen> {
    std::thread::spawn(move || {
        let mut seen = Seen::default();
        let _ = run_chip(&mut master, &behaviour, &mut seen);
        seen
    })
}

struct Rig {
    dir: tempfile::TempDir,
    tty: PathBuf,
    keep: File,
    chip: JoinHandle<Seen>,
}

impl Rig {
    fn new(behaviour: Behaviour, with_sleep: bool) -> Rig {
        let dir = tempfile::tempdir().unwrap();
        for (n, kind, name) in [
            (0, "bluetooth", "hci0"),
            (1, "wlan", "phy0"),
            (2, "bluetooth", "bt"),
        ] {
            let d = dir.path().join(format!("rfkill/rfkill{n}"));
            fs::create_dir_all(&d).unwrap();
            for (file, text) in [
                ("type", kind),
                ("name", name),
                ("state", "0"),
                ("soft", "1"),
                ("hard", "0"),
            ] {
                fs::write(d.join(file), format!("{text}\n")).unwrap();
            }
        }
        if with_sleep {
            fs::create_dir_all(dir.path().join("sleep")).unwrap();
            for file in ["btwake", "lpm", "btwrite"] {
                fs::write(dir.path().join("sleep").join(file), "").unwrap();
            }
        }
        fs::write(dir.path().join("address"), "dc:44:60:78:f9:c1\n").unwrap();
        let (master, tty) = pty();
        let keep = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY)
            .open(&tty)
            .unwrap();
        let chip = fake_chip(master, behaviour);
        Rig {
            dir,
            tty,
            keep,
            chip,
        }
    }

    fn file(&self, path: &str) -> String {
        fs::read_to_string(self.dir.path().join(path)).unwrap_or_default()
    }

    fn run(&self, image: &[u8]) -> (Result<[u8; 6], String>, Vec<String>) {
        let rfkill = self.dir.path().join("rfkill");
        let sleep = self.dir.path().join("sleep");
        let address = self.dir.path().join("address");
        let paths = Paths {
            tty: &self.tty,
            rfkill: &rfkill,
            sleep: &sleep,
            wlan_address: &address,
        };
        let mut lines = Vec::new();
        let result = prepare(&paths, image, &mut |line: String| lines.push(line));
        for line in &lines {
            println!("{line}");
        }
        (result.map(|ready| ready.address()), lines)
    }

    fn finish(self) -> Seen {
        drop(self.keep);
        self.chip.join().expect("the simulated chip panicked")
    }
}

fn image(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 + 3) as u8).collect()
}

fn logged(lines: &[String], text: &str) -> bool {
    lines.iter().any(|l| l.contains(text))
}

#[test]
fn a_simulated_chip_takes_the_whole_bring_up() {
    let rig = Rig::new(Behaviour::default(), true);
    let image = image(3000);
    let (result, lines) = rig.run(&image);
    assert_eq!(
        result.map(address_text),
        Ok("de:44:60:78:f9:c3".to_string())
    );
    assert!(logged(&lines, "firmware uploaded: 3 chunks"), "{lines:#?}");
    assert!(logged(&lines, "/btwake = 1"), "{lines:#?}");
    assert!(logged(&lines, "/lpm = 0"), "{lines:#?}");
    assert_eq!(rig.file("rfkill/rfkill2/state"), "1");
    assert_eq!(rig.file("rfkill/rfkill0/state"), "0\n");
    assert_eq!(rig.file("sleep/btwake"), "1");
    assert_eq!(rig.file("sleep/lpm"), "0");
    assert_eq!(rig.file("sleep/btwrite"), "");
    let seen = rig.finish();
    assert_eq!(seen.syncs, 2);
    assert_eq!(seen.speed, Some(1_500_000));
    assert_eq!(seen.memory, image);
    assert_eq!(seen.jumped_to, Some(0));
    assert_eq!(seen.hci, vec![0x0C03, 0xFC18, 0xFC0A, 0x0C03, 0x1009]);
    assert_eq!(seen.address, Some([0xDE, 0x44, 0x60, 0x78, 0xF9, 0xC3]));
}

#[test]
fn a_silent_boot_rom_gets_a_power_cycle() {
    let rig = Rig::new(
        Behaviour {
            silent_syncs: 20,
            ..Behaviour::default()
        },
        false,
    );
    let (result, lines) = rig.run(&image(100));
    assert!(result.is_ok(), "{result:?}");
    assert!(
        logged(&lines, "silent after 16 tries, power cycle 1"),
        "{lines:#?}"
    );
    assert!(
        logged(&lines, "answered at 115200 after 21 tries"),
        "{lines:#?}"
    );
    assert!(logged(&lines, "/btwake absent, skipped"), "{lines:#?}");
    let seen = rig.finish();
    assert_eq!(seen.syncs, 22);
    assert_eq!(seen.memory, image(100));
}

#[test]
fn a_chunk_the_boot_rom_refuses_stops_the_upload() {
    let rig = Rig::new(
        Behaviour {
            fail_chunk: Some(0x400),
            ..Behaviour::default()
        },
        true,
    );
    let (result, _) = rig.run(&image(3000));
    let e = result.unwrap_err();
    assert!(
        e.contains("chunk at 0x400") && e.contains("checksum"),
        "{e}"
    );
    let seen = rig.finish();
    assert_eq!(seen.memory, image(1024));
    assert_eq!(seen.jumped_to, None);
    assert!(seen.hci.is_empty());
}

#[test]
fn no_wifi_address_stops_before_the_radio_is_touched() {
    let rig = Rig::new(Behaviour::default(), true);
    fs::remove_file(rig.dir.path().join("address")).unwrap();
    let (result, _) = rig.run(&image(100));
    assert!(result.unwrap_err().contains("Wi-Fi must be up first"));
    assert_eq!(rig.file("rfkill/rfkill2/state"), "0\n");
    let seen = rig.finish();
    assert_eq!(seen.syncs, 0);
}
