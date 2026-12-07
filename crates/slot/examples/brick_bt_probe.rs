#[cfg(feature = "brick")]
mod probe {
    use std::collections::BTreeMap;
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::path::Path;
    use std::process::ExitCode;
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    use slot::ble::cmd;
    use slot::brick_bt::{address_text, attach};

    const AF_BLUETOOTH: libc::c_int = 31;
    const BTPROTO_HCI: libc::c_int = 1;
    const SOL_HCI: libc::c_int = 0;
    const HCI_FILTER: libc::c_int = 2;
    const HCI_CHANNEL_RAW: u16 = 0;
    const HCIDEVUP: u32 = 0x4004_48C9;

    const HCI_EVENT_PKT: u8 = 0x04;
    const EVT_CMD_COMPLETE: u8 = 0x0E;
    const EVT_CMD_STATUS: u8 = 0x0F;
    const EVT_LE_META: u8 = 0x3E;
    const LE_ADVERTISING_REPORT: u8 = 0x02;

    const OGF_INFO: u8 = 0x04;
    const READ_LOCAL_VERSION: u16 = 0x0001;
    const OGF_LE: u8 = 0x08;
    const LE_READ_FEATURES: u16 = 0x0003;
    const LE_SET_ADV_PARAMS: u16 = 0x0006;
    const LE_SET_ADV_DATA: u16 = 0x0008;
    const LE_SET_ADV_ENABLE: u16 = 0x000A;
    const LE_SET_SCAN_PARAMS: u16 = 0x000B;
    const LE_SET_SCAN_ENABLE: u16 = 0x000C;
    const LE_READ_STATES: u16 = 0x001C;

    const SCAN_PARAMS: [u8; 7] = [0x01, 0x60, 0x00, 0x30, 0x00, 0x00, 0x00];
    const ADV_NONCONN_IND: u8 = 0x03;
    const TEST_COMPANY: u16 = 0xFFFF;
    const PAYLOAD: &[u8] = b"slot-brick-probe";

    const DEFAULT_SECONDS: u64 = 10;
    const NODE_WAIT: Duration = Duration::from_secs(5);
    const GONE_WAIT: Duration = Duration::from_secs(2);
    const CMD_WAIT: Duration = Duration::from_millis(1000);
    const POLL: Duration = Duration::from_millis(10);

    #[repr(C)]
    struct SockaddrHci {
        hci_family: libc::sa_family_t,
        hci_dev: u16,
        hci_channel: u16,
    }

    #[repr(C)]
    struct HciFilter {
        type_mask: u32,
        event_mask: [u32; 2],
        opcode: u16,
    }

    fn os(what: &str) -> String {
        format!("{what}: {}", io::Error::last_os_error())
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn wire_address(addr: &[u8]) -> [u8; 6] {
        let mut out = [0u8; 6];
        for (o, b) in out.iter_mut().zip(addr.iter().rev()) {
            *o = *b;
        }
        out
    }

    struct Hci {
        fd: OwnedFd,
    }

    impl Hci {
        fn open(index: u16) -> Result<(Hci, bool), String> {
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
            let mut was_up = false;
            if unsafe { libc::ioctl(raw, HCIDEVUP as _, index as libc::c_ulong) } < 0 {
                let e = io::Error::last_os_error();
                if e.raw_os_error() != Some(libc::EALREADY) {
                    return Err(format!("HCIDEVUP hci{index}: {e}"));
                }
                was_up = true;
            }
            let addr = SockaddrHci {
                hci_family: AF_BLUETOOTH as libc::sa_family_t,
                hci_dev: index,
                hci_channel: HCI_CHANNEL_RAW,
            };
            let bound = unsafe {
                libc::bind(
                    raw,
                    &addr as *const SockaddrHci as *const libc::sockaddr,
                    std::mem::size_of::<SockaddrHci>() as libc::socklen_t,
                )
            };
            if bound < 0 {
                return Err(os(&format!("bind hci{index}")));
            }
            let filter = HciFilter {
                type_mask: 1 << HCI_EVENT_PKT,
                event_mask: [u32::MAX; 2],
                opcode: 0,
            };
            let set = unsafe {
                libc::setsockopt(
                    raw,
                    SOL_HCI,
                    HCI_FILTER,
                    &filter as *const HciFilter as *const libc::c_void,
                    std::mem::size_of::<HciFilter>() as libc::socklen_t,
                )
            };
            if set < 0 {
                return Err(os("hci filter"));
            }
            Ok((Hci { fd }, was_up))
        }

        fn read(&self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            let mut pfd = libc::pollfd {
                fd: self.fd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let ms = wait.as_millis() as libc::c_int;
            let n = unsafe { libc::poll(&mut pfd, 1, ms) };
            if n < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    return Ok(None);
                }
                return Err(format!("poll: {e}"));
            }
            if n == 0 {
                return Ok(None);
            }
            let mut buf = vec![0u8; 260];
            let got = unsafe {
                libc::read(
                    self.fd.as_raw_fd(),
                    buf.as_mut_ptr() as *mut libc::c_void,
                    buf.len(),
                )
            };
            if got < 0 {
                return Err(os("read"));
            }
            buf.truncate(got as usize);
            Ok(Some(buf))
        }

        fn request(&self, ogf: u8, ocf: u16, params: &[u8]) -> Result<Vec<u8>, String> {
            let packet = cmd(ogf, ocf, params);
            let wrote = unsafe {
                libc::write(
                    self.fd.as_raw_fd(),
                    packet.as_ptr() as *const libc::c_void,
                    packet.len(),
                )
            };
            if wrote != packet.len() as isize {
                return Err(os(&format!("write {ogf:#04x}/{ocf:#06x}")));
            }
            let opcode = [packet[1], packet[2]];
            let end = Instant::now() + CMD_WAIT;
            while Instant::now() < end {
                let Some(e) = self.read(end.saturating_duration_since(Instant::now()))? else {
                    continue;
                };
                match e.get(1) {
                    Some(&EVT_CMD_COMPLETE) if e.len() >= 7 && e[4..6] == opcode => {
                        return Ok(e[6..].to_vec());
                    }
                    Some(&EVT_CMD_STATUS) if e.len() >= 7 && e[5..7] == opcode && e[3] != 0 => {
                        return Ok(vec![e[3]]);
                    }
                    _ => {}
                }
            }
            Err(format!("command {ogf:#04x}/{ocf:#06x} not answered"))
        }

        fn send(&self, ogf: u8, ocf: u16, params: &[u8]) -> Result<Vec<u8>, String> {
            let ret = self.request(ogf, ocf, params)?;
            match ret.first() {
                Some(0) => Ok(ret),
                Some(status) => Err(format!(
                    "command {ogf:#04x}/{ocf:#06x} status {status:#04x}"
                )),
                None => Err(format!("command {ogf:#04x}/{ocf:#06x} empty reply")),
            }
        }
    }

    struct Report {
        kind: u8,
        addr_type: u8,
        addr: [u8; 6],
        len: usize,
        rssi: i8,
    }

    fn reports(event: &[u8]) -> Vec<Report> {
        let [HCI_EVENT_PKT, EVT_LE_META, _, LE_ADVERTISING_REPORT, count, rest @ ..] = event else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut i = 0;
        for _ in 0..*count {
            if i + 9 > rest.len() {
                break;
            }
            let len = rest[i + 8] as usize;
            if i + 9 + len + 1 > rest.len() {
                break;
            }
            out.push(Report {
                kind: rest[i],
                addr_type: rest[i + 1],
                addr: wire_address(&rest[i + 2..i + 8]),
                len,
                rssi: rest[i + 9 + len] as i8,
            });
            i += 9 + len + 1;
        }
        out
    }

    fn kind_name(kind: u8) -> &'static str {
        match kind {
            0x00 => "ADV_IND",
            0x01 => "ADV_DIRECT_IND",
            0x02 => "ADV_SCAN_IND",
            0x03 => "ADV_NONCONN_IND",
            0x04 => "SCAN_RSP",
            _ => "other",
        }
    }

    fn wait_for(node: &Path, present: bool, limit: Duration) -> Option<Duration> {
        let start = Instant::now();
        while node.exists() != present {
            if start.elapsed() >= limit {
                return None;
            }
            sleep(POLL);
        }
        Some(start.elapsed())
    }

    fn le_u16(b: &[u8], at: usize) -> u16 {
        u16::from_le_bytes([b[at], b[at + 1]])
    }

    fn le_u64(b: &[u8]) -> u64 {
        let mut v = [0u8; 8];
        v.copy_from_slice(&b[..8]);
        u64::from_le_bytes(v)
    }

    fn version(hci: &Hci) -> Result<String, String> {
        let r = hci.send(OGF_INFO, READ_LOCAL_VERSION, &[])?;
        if r.len() < 9 {
            return Err(format!("short reply {}", hex(&r)));
        }
        Ok(format!(
            "HCI version {} revision {:#06x}, LMP version {} subversion {:#06x}, manufacturer {}",
            r[1],
            le_u16(&r, 2),
            r[4],
            le_u16(&r, 7),
            le_u16(&r, 5)
        ))
    }

    fn mask(hci: &Hci, ocf: u16) -> Result<String, String> {
        let r = hci.send(OGF_LE, ocf, &[])?;
        if r.len() < 9 {
            return Err(format!("short reply {}", hex(&r)));
        }
        Ok(format!(
            "{:#018x} (bytes {})",
            le_u64(&r[1..]),
            hex(&r[1..9])
        ))
    }

    struct Seen {
        addr_type: u8,
        kinds: Vec<u8>,
        reports: usize,
        rssi: i8,
    }

    fn listen(hci: &Hci, seconds: u64) -> Result<(), String> {
        hci.send(OGF_LE, LE_SET_SCAN_PARAMS, &SCAN_PARAMS)?;
        hci.send(OGF_LE, LE_SET_SCAN_ENABLE, &[0x01, 0x00])?;
        println!("scan: active, interval 0x0060, window 0x0030, for {seconds} s");
        let end = Instant::now() + Duration::from_secs(seconds);
        let mut seen: BTreeMap<[u8; 6], Seen> = BTreeMap::new();
        let mut total = 0usize;
        while Instant::now() < end {
            let wait = end
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(100));
            let Some(event) = hci.read(wait)? else {
                continue;
            };
            for r in reports(&event) {
                total += 1;
                let entry = seen.entry(r.addr).or_insert(Seen {
                    addr_type: r.addr_type,
                    kinds: Vec::new(),
                    reports: 0,
                    rssi: r.rssi,
                });
                entry.reports += 1;
                entry.rssi = r.rssi;
                if !entry.kinds.contains(&r.kind) {
                    entry.kinds.push(r.kind);
                    println!(
                        "scan: {} ({}) {} rssi {} dBm, {} data bytes",
                        address_text(r.addr),
                        if r.addr_type == 0 { "public" } else { "random" },
                        kind_name(r.kind),
                        r.rssi,
                        r.len
                    );
                }
            }
        }
        println!(
            "scan: {} advertisers, {total} reports in {seconds} s",
            seen.len()
        );
        for (addr, s) in &seen {
            println!(
                "scan:   {} type {} reports {} last rssi {} dBm, {}",
                address_text(*addr),
                s.addr_type,
                s.reports,
                s.rssi,
                s.kinds
                    .iter()
                    .map(|k| kind_name(*k))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        if total == 0 {
            return Err("heard no advertiser".into());
        }
        Ok(())
    }

    fn scan(hci: &Hci, seconds: u64) -> Result<(), String> {
        let heard = listen(hci, seconds);
        let off = hci
            .send(OGF_LE, LE_SET_SCAN_ENABLE, &[0x00, 0x00])
            .map(|_| ());
        println!("scan: disabled: {}", outcome(&off));
        heard.and(off)
    }

    fn advert_data() -> Vec<u8> {
        let mut ad = vec![0x02, 0x01, 0x06, (3 + PAYLOAD.len()) as u8, 0xFF];
        ad.extend_from_slice(&TEST_COMPANY.to_le_bytes());
        ad.extend_from_slice(PAYLOAD);
        ad
    }

    fn broadcast(hci: &Hci, seconds: u64, address: [u8; 6]) -> Result<(), String> {
        let mut params = vec![0xA0, 0x00, 0xF0, 0x00, ADV_NONCONN_IND, 0x00, 0x00];
        params.extend_from_slice(&[0; 6]);
        params.extend_from_slice(&[0x07, 0x00]);
        hci.send(OGF_LE, LE_SET_ADV_PARAMS, &params)?;
        let ad = advert_data();
        let mut data = [0u8; 32];
        data[0] = ad.len() as u8;
        data[1..=ad.len()].copy_from_slice(&ad);
        hci.send(OGF_LE, LE_SET_ADV_DATA, &data)?;
        hci.send(OGF_LE, LE_SET_ADV_ENABLE, &[0x01])?;
        println!(
            "advertise: non-connectable from {}, manufacturer {TEST_COMPANY:#06x} {:?}, for {seconds} s",
            address_text(address),
            String::from_utf8_lossy(PAYLOAD)
        );
        let end = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < end {
            let wait = end
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(100));
            hci.read(wait)?;
        }
        Ok(())
    }

    fn advertise(hci: &Hci, seconds: u64, address: [u8; 6]) -> Result<(), String> {
        let sent = broadcast(hci, seconds, address);
        let off = hci.send(OGF_LE, LE_SET_ADV_ENABLE, &[0x00]).map(|_| ());
        println!("advertise: disabled: {}", outcome(&off));
        sent.and(off)
    }

    fn outcome(r: &Result<(), String>) -> String {
        match r {
            Ok(()) => "ok".into(),
            Err(e) => format!("FAILED: {e}"),
        }
    }

    fn step(name: &str, r: Result<String, String>) -> bool {
        match r {
            Ok(text) => {
                println!("{name}: {text}");
                true
            }
            Err(e) => {
                println!("{name}: FAILED: {e}");
                false
            }
        }
    }

    fn quiet(hci: &Hci) -> bool {
        let mut ok = true;
        for (name, ocf, params) in [
            ("advertising", LE_SET_ADV_ENABLE, &[0x00][..]),
            ("scanning", LE_SET_SCAN_ENABLE, &[0x00, 0x00][..]),
        ] {
            match hci.request(OGF_LE, ocf, params) {
                Ok(ret) => println!("end: {name} off, status {}", hex(&ret)),
                Err(e) => {
                    println!("end: {name} off FAILED: {e}");
                    ok = false;
                }
            }
        }
        ok
    }

    fn run(index: u16, address: [u8; 6], scan_s: u64, advertise_s: u64) -> bool {
        let node = Path::new("/sys/class/bluetooth").join(format!("hci{index}"));
        match wait_for(&node, true, NODE_WAIT) {
            Some(t) => println!("{} present after {} ms", node.display(), t.as_millis()),
            None => {
                println!(
                    "{} FAILED: absent after {} s",
                    node.display(),
                    NODE_WAIT.as_secs()
                );
                return false;
            }
        }
        let up = Instant::now();
        let hci = match Hci::open(index) {
            Ok((hci, was_up)) => {
                println!(
                    "hci{index} up in {} ms{}",
                    up.elapsed().as_millis(),
                    if was_up { " (already up)" } else { "" }
                );
                hci
            }
            Err(e) => {
                println!("hci{index} up FAILED: {e}");
                return false;
            }
        };
        let mut ok = true;
        ok &= step("version", version(&hci));
        ok &= step("le features", mask(&hci, LE_READ_FEATURES));
        ok &= step("le states", mask(&hci, LE_READ_STATES));
        let scanned = scan(&hci, scan_s);
        ok &= step("scan", scanned.map(|()| "ok".into()));
        let advertised = advertise(&hci, advertise_s, address);
        ok &= step("advertise", advertised.map(|()| "ok".into()));
        ok &= quiet(&hci);
        ok
    }

    fn seconds(arg: Option<&String>) -> Option<u64> {
        match arg {
            None => Some(DEFAULT_SECONDS),
            Some(text) => text.parse().ok(),
        }
    }

    pub fn main() -> ExitCode {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let (Some(firmware), Some(scan_s), Some(advertise_s)) =
            (args.first(), seconds(args.get(1)), seconds(args.get(2)))
        else {
            println!("usage: brick_bt_probe <firmware path> [scan seconds] [advertise seconds]");
            return ExitCode::from(2);
        };
        let start = Instant::now();
        let mut log = |line: String| println!("attach: {line}");
        let attached = match attach(Path::new(firmware), &mut log) {
            Ok(a) => a,
            Err(e) => {
                println!(
                    "attach FAILED after {} ms: {e}",
                    start.elapsed().as_millis()
                );
                return ExitCode::FAILURE;
            }
        };
        let index = attached.hci();
        let ok = run(index, attached.address(), scan_s, advertise_s);
        drop(attached);
        let node = Path::new("/sys/class/bluetooth").join(format!("hci{index}"));
        let gone = match wait_for(&node, false, GONE_WAIT) {
            Some(t) => {
                println!(
                    "detached: {} gone after {} ms",
                    node.display(),
                    t.as_millis()
                );
                true
            }
            None => {
                println!("detached FAILED: {} still present", node.display());
                false
            }
        };
        println!(
            "probe {} in {} ms",
            if ok && gone { "passed" } else { "FAILED" },
            start.elapsed().as_millis()
        );
        if ok && gone {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }
}

#[cfg(feature = "brick")]
fn main() -> std::process::ExitCode {
    probe::main()
}

#[cfg(not(feature = "brick"))]
fn main() {}
