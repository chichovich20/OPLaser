// GRBL serial communication (CH340/CH341, CP210x and FTDI adapters, and boards with native USB).
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

pub const GRBL_RX_BUFFER: usize = 127;

#[derive(Clone, Debug)]
pub struct PortEntry {
    pub name: String,
    pub desc: String,
    pub chip: Option<&'static str>,
}

impl PortEntry {
    pub fn label(&self) -> String {
        match self.chip {
            Some(c) => format!("{} ({})", self.name, c),
            None => self.name.clone(),
        }
    }
}

/// Identify common USB-serial chips used by laser engravers.
pub fn chip_name(vid: u16, pid: u16) -> Option<&'static str> {
    match (vid, pid) {
        (0x1A86, 0x7523) => Some("CH340"),
        (0x1A86, 0x7522) => Some("CH340K"),
        (0x1A86, 0x5523) => Some("CH341"),
        (0x1A86, 0x55D4) => Some("CH9102"),
        (0x1A86, 0x55D3) => Some("CH343"),
        (0x1A86, _) => Some("WCH CH34x"),
        (0x0403, _) => Some("FTDI"),
        (0x10C4, _) => Some("CP210x"),
        (0x2341, _) | (0x2A03, _) => Some("Arduino"),
        (0x0483, _) => Some("STM32"),
        (0x303A, _) => Some("ESP32"),
        _ => None,
    }
}

/// The driver a USB chip needs on Windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UsbDriver {
    Ch340,
    Cp210x,
    Ftdi,
    /// Native USB serial (STM32, ESP32-S2/S3, Arduino): Windows 10/11 already includes it.
    Native,
}

pub fn driver_for(vid: u16) -> Option<UsbDriver> {
    match vid {
        0x1A86 => Some(UsbDriver::Ch340),
        0x10C4 => Some(UsbDriver::Cp210x),
        0x0403 => Some(UsbDriver::Ftdi),
        0x0483 | 0x303A | 0x2341 | 0x2A03 => Some(UsbDriver::Native),
        _ => None,
    }
}

fn is_wch(p: &PortEntry) -> bool {
    p.chip.map(|c| c.starts_with("CH") || c.starts_with("WCH")).unwrap_or(false)
}

/// The port to connect to by itself: the last one used, else a CH340, else another known chip.
/// Those other chips are also common in printers and instruments, so with several of them the user chooses.
pub fn pick_port(ports: &[PortEntry], last: &str) -> Option<String> {
    if let Some(p) = ports.iter().find(|p| !last.is_empty() && p.name == last).or_else(|| ports.iter().find(|p| is_wch(p))) {
        return Some(p.name.clone());
    }
    let mut known = ports.iter().filter(|p| p.chip.is_some());
    match (known.next(), known.next()) {
        (Some(p), None) => Some(p.name.clone()),
        _ => None,
    }
}

/// Raise both control lines. Native USB boards only talk with DTR on, and with an ESP32 the two lines
/// must match: one alone can restart the board or leave it in programming mode.
fn raise_lines(p: &mut dyn serialport::SerialPort) {
    let _ = p.write_data_terminal_ready(true);
    let _ = p.write_request_to_send(true);
}

/// A USB chip found by the driver check.
#[derive(Clone, Debug, PartialEq)]
pub struct UsbDevice {
    pub name: String,
    /// Windows device problem code: 0 = working.
    pub code: i32,
    pub driver: UsbDriver,
}

/// Reads one "name|problem code|vendor id" line of the driver check.
fn parse_usb_line(l: &str) -> Option<UsbDevice> {
    let mut it = l.trim().rsplitn(3, '|');
    let driver = driver_for(u16::from_str_radix(it.next()?.trim(), 16).ok()?)?;
    let code = it.next()?.trim().parse().ok()?;
    let name = it.next()?.trim();
    Some(UsbDevice { name: if name.is_empty() { "USB".into() } else { name.into() }, code, driver })
}

pub fn list_ports() -> Vec<PortEntry> {
    let mut out = vec![];
    if let Ok(ports) = serialport::available_ports() {
        for p in ports {
            let (desc, chip) = match &p.port_type {
                serialport::SerialPortType::UsbPort(u) => {
                    let d = u.product.clone().or(u.manufacturer.clone()).unwrap_or_else(|| format!("USB {:04X}:{:04X}", u.vid, u.pid));
                    (d, chip_name(u.vid, u.pid))
                }
                serialport::SerialPortType::BluetoothPort => ("Bluetooth".into(), None),
                serialport::SerialPortType::PciPort => ("PCI".into(), None),
                serialport::SerialPortType::Unknown => (String::new(), None),
            };
            out.push(PortEntry { name: p.port_name, desc, chip });
        }
    }
    // CH340 first, then the other known chips, then the rest by name
    out.sort_by(|a, b| {
        let rank = |p: &PortEntry| if is_wch(p) { 0 } else if p.chip.is_some() { 1 } else { 2 };
        rank(a).cmp(&rank(b)).then(natural_key(&a.name).cmp(&natural_key(&b.name)))
    });
    out
}

fn natural_key(s: &str) -> (String, u32) {
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    (s.chars().filter(|c| !c.is_ascii_digit()).collect(), digits.parse().unwrap_or(0))
}

/// Windows: list the plugged-in USB chips used by lasers and whether their driver works.
pub fn find_usb_devices() -> Vec<UsbDevice> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let script = "Get-CimInstance Win32_PnPEntity | Where-Object { $_.DeviceID -match '^USB\\\\VID_(1A86|10C4|0403|0483|303A|2341|2A03)&' } | ForEach-Object { \"$($_.Name)|$($_.ConfigManagerErrorCode)|$($_.DeviceID.Substring(8,4))\" }";
        if let Ok(out) = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(0x08000000)
            .output()
        {
            let s = String::from_utf8_lossy(&out.stdout);
            return s.lines().filter_map(parse_usb_line).collect();
        }
    }
    vec![]
}

/// Open a port and wait for the GRBL greeting. Returns the banner if found.
pub fn probe_grbl(port: &str, baud: u32) -> Option<String> {
    let mut p = serialport::new(port, baud).timeout(Duration::from_millis(50)).open().ok()?;
    raise_lines(p.as_mut());
    let _ = p.write_all(b"\r\n\r\n");
    let start = Instant::now();
    let mut acc = String::new();
    let mut buf = [0u8; 256];
    let mut asked = false;
    while start.elapsed() < Duration::from_millis(3000) {
        if let Ok(n) = p.read(&mut buf) {
            acc.push_str(&String::from_utf8_lossy(&buf[..n]));
            for line in acc.lines() {
                if line.to_ascii_lowercase().starts_with("grbl") || line.contains("[VER:") {
                    return Some(line.trim().to_string());
                }
            }
        }
        if !asked && start.elapsed() > Duration::from_millis(1500) {
            let _ = p.write_all(b"$I\n");
            asked = true;
        }
        if asked && acc.contains("ok") && acc.contains('[') {
            return Some("GRBL".into());
        }
    }
    None
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub state: String,
    pub mpos: [f64; 3],
    pub wpos: [f64; 3],
    pub feed: f64,
    pub spindle: f64,
    pub wco: [f64; 3],
}

pub enum ToSerial {
    Connect { port: String, baud: u32 },
    Disconnect,
    Line(String),
    Realtime(u8),
    Job(Vec<String>),
    Stop,
}

pub enum FromSerial {
    Connected(String),
    Disconnected(Option<String>),
    Rx(String),
    Tx(String),
    Status(Status),
    Progress { acked: usize, total: usize },
    JobFinished { ok: bool, msg: String },
    Banner(String),
    Alarm(String),
    /// An open connection broke (the reason as the system gave it).
    Lost(String),
}

pub fn parse_status(line: &str, prev: &Status) -> Status {
    let mut st = prev.clone();
    let inner = line.trim().trim_start_matches('<').trim_end_matches('>');
    let mut parts = inner.split('|');
    if let Some(s) = parts.next() {
        st.state = s.to_string();
    }
    let nums = |s: &str| -> [f64; 3] {
        let v: Vec<f64> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        [*v.first().unwrap_or(&0.0), *v.get(1).unwrap_or(&0.0), *v.get(2).unwrap_or(&0.0)]
    };
    let mut have_m = false;
    let mut have_w = false;
    for p in parts {
        if let Some(v) = p.strip_prefix("MPos:") {
            st.mpos = nums(v);
            have_m = true;
        } else if let Some(v) = p.strip_prefix("WPos:") {
            st.wpos = nums(v);
            have_w = true;
        } else if let Some(v) = p.strip_prefix("WCO:") {
            st.wco = nums(v);
        } else if let Some(v) = p.strip_prefix("FS:") {
            let n = nums(v);
            st.feed = n[0];
            st.spindle = n[1];
        } else if let Some(v) = p.strip_prefix("F:") {
            st.feed = nums(v)[0];
        }
    }
    if have_m && !have_w {
        for i in 0..3 {
            st.wpos[i] = st.mpos[i] - st.wco[i];
        }
    } else if have_w && !have_m {
        for i in 0..3 {
            st.mpos[i] = st.wpos[i] + st.wco[i];
        }
    }
    st
}

pub fn alarm_text(code: &str) -> &'static str {
    match code.trim() {
        "1" => "Hard limit triggered",
        "2" => "Soft limit: target outside machine travel",
        "3" => "Reset while in motion, position lost - re-home",
        "4" => "Probe fail",
        "5" => "Probe fail",
        "6" => "Homing fail: reset during homing",
        "7" => "Homing fail: door opened",
        "8" => "Homing fail: could not clear limit switch",
        "9" => "Homing fail: limit switch not found",
        _ => "Alarm",
    }
}

pub fn error_text(code: &str) -> &'static str {
    match code.trim() {
        "1" => "G-code word missing letter",
        "2" => "Bad number format",
        "3" => "Invalid $ statement",
        "8" => "Not idle (command only valid when idle)",
        "9" => "Locked: alarm or jog state - unlock with $X",
        "15" => "Jog target exceeds machine travel",
        "20" => "Unsupported G-code command",
        "22" => "Feed rate not set",
        "24" | "25" => "G-code command conflict",
        "33" => "Invalid motion target",
        _ => "",
    }
}

pub fn spawn(ctx: eframe::egui::Context) -> (Sender<ToSerial>, Receiver<FromSerial>) {
    let (tx_cmd, rx_cmd) = channel::<ToSerial>();
    let (tx_evt, rx_evt) = channel::<FromSerial>();
    std::thread::spawn(move || worker(rx_cmd, tx_evt, ctx));
    (tx_cmd, rx_evt)
}

fn worker(rx: Receiver<ToSerial>, tx: Sender<FromSerial>, ctx: eframe::egui::Context) {
    let mut port: Option<Box<dyn serialport::SerialPort>> = None;
    let mut manual: VecDeque<String> = VecDeque::new();
    let mut job: VecDeque<String> = VecDeque::new();
    let mut job_total = 0usize;
    let mut job_acked = 0usize;
    let mut job_active = false;
    // bytes of each line GRBL has not answered yet, with its text when it belongs to the job
    let mut pending: VecDeque<(usize, Option<String>)> = VecDeque::new();
    let mut rxbuf = String::new();
    let mut last_poll = Instant::now();
    let mut status = Status::default();
    let mut last_progress = Instant::now();
    let mut read_errors = 0u32;
    let send = |tx: &Sender<FromSerial>, e: FromSerial| {
        let _ = tx.send(e);
        ctx.request_repaint();
    };
    loop {
        // commands
        loop {
            let cmd = if port.is_none() {
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(c) => Some(c),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                    Err(_) => return,
                }
            } else {
                match rx.try_recv() {
                    Ok(c) => Some(c),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => return,
                }
            };
            let Some(cmd) = cmd else { break };
            match cmd {
                ToSerial::Connect { port: name, baud } => {
                    if let Some(mut p) = port.take() {
                        laser_off(p.as_mut(), job_active);
                    }
                    match serialport::new(&name, baud).timeout(Duration::from_millis(READ_TIMEOUT_MS)).open() {
                        Ok(mut p) => {
                            raise_lines(p.as_mut());
                            let _ = p.write_all(b"\r\n\r\n");
                            port = Some(p);
                            manual.clear();
                            job.clear();
                            pending.clear();
                            rxbuf.clear();
                            job_active = false;
                            read_errors = 0;
                            send(&tx, FromSerial::Connected(name));
                        }
                        Err(e) => send(&tx, FromSerial::Disconnected(Some(format!("{}: {}", name, e)))),
                    }
                }
                ToSerial::Disconnect => {
                    // never leave the laser burning or the job running with nobody watching
                    if let Some(mut p) = port.take() {
                        laser_off(p.as_mut(), job_active);
                    }
                    job.clear();
                    manual.clear();
                    pending.clear();
                    if job_active {
                        job_active = false;
                        send(&tx, FromSerial::JobFinished { ok: false, msg: "Disconnected".into() });
                    }
                    send(&tx, FromSerial::Disconnected(None));
                }
                ToSerial::Line(l) => manual.push_back(l),
                ToSerial::Realtime(b) => {
                    if let Some(p) = port.as_mut() {
                        let _ = write_robust(p.as_mut(), &[b]);
                        if b == 0x18 {
                            pending.clear();
                            manual.clear();
                            job.clear();
                            if job_active {
                                job_active = false;
                                send(&tx, FromSerial::JobFinished { ok: false, msg: "Stopped".into() });
                            }
                        }
                    }
                }
                ToSerial::Job(lines) => {
                    job = lines.into_iter().map(clean_line).filter(|l| !l.is_empty()).collect();
                    job_total = job.len();
                    job_acked = 0;
                    job_active = true;
                    send(&tx, FromSerial::Progress { acked: 0, total: job_total });
                }
                ToSerial::Stop => {
                    if let Some(p) = port.as_mut() {
                        halt(p.as_mut());
                    }
                    job.clear();
                    pending.clear();
                    manual.clear();
                    if job_active {
                        job_active = false;
                        send(&tx, FromSerial::JobFinished { ok: false, msg: "Stopped".into() });
                    }
                }
            }
        }
        let Some(p) = port.as_mut() else { continue };
        let mut lost: Option<String> = None;
        // send lines while the GRBL buffer has room (character counting)
        loop {
            let used: usize = pending.iter().map(|x| x.0).sum();
            let (line, is_job) = if let Some(l) = manual.front() {
                (l.clone(), false)
            } else if let Some(l) = job.front() {
                (l.clone(), true)
            } else {
                break;
            };
            let len = line.len() + 1;
            if used + len > GRBL_RX_BUFFER && !pending.is_empty() {
                break;
            }
            if let Err(e) = write_robust(p.as_mut(), format!("{}\n", line).as_bytes()) {
                lost = Some(e);
                break;
            }
            if is_job {
                job.pop_front();
                pending.push_back((len, Some(line)));
            } else {
                manual.pop_front();
                pending.push_back((len, None));
                send(&tx, FromSerial::Tx(line));
            }
        }
        // status poll
        if last_poll.elapsed() > Duration::from_millis(250) {
            if let Err(e) = write_robust(p.as_mut(), b"?") {
                lost = Some(e);
            }
            last_poll = Instant::now();
        }
        // read
        let mut buf = [0u8; 1024];
        match p.read(&mut buf) {
            Ok(0) => {}
            Ok(n) => {
                read_errors = 0;
                rxbuf.push_str(&String::from_utf8_lossy(&buf[..n]))
            }
            Err(e) if transient(&e) => {}
            Err(e) => {
                // one bad read is not a lost connection: only give up when it keeps failing
                read_errors += 1;
                if read_errors >= READ_ERRORS_BEFORE_LOST {
                    lost = Some(e.to_string());
                } else {
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
        while let Some(i) = rxbuf.find('\n') {
            let line: String = rxbuf[..i].trim().to_string();
            rxbuf.drain(..=i);
            if line.is_empty() {
                continue;
            }
            if line.starts_with('<') {
                status = parse_status(&line, &status);
                send(&tx, FromSerial::Status(status.clone()));
            } else if line == "ok" || line.starts_with("error") {
                let (_, job_line) = pending.pop_front().unwrap_or((0, None));
                if let Some(sent) = job_line {
                    job_acked += 1;
                    if line.starts_with("error") {
                        let code = line.trim_start_matches("error:");
                        let reason = format!("{} {}", line, error_text(code)).trim_end().to_string();
                        send(&tx, FromSerial::Rx(reason.clone()));
                        // going on would burn a piece with a move missing
                        halt(p.as_mut());
                        job.clear();
                        manual.clear();
                        pending.clear();
                        job_active = false;
                        send(&tx, FromSerial::JobFinished { ok: false, msg: format!("{REJECTED} {sent} ({reason})") });
                        continue;
                    }
                    if last_progress.elapsed() > Duration::from_millis(100) || job_acked == job_total {
                        send(&tx, FromSerial::Progress { acked: job_acked, total: job_total });
                        last_progress = Instant::now();
                    }
                    if job_active && job.is_empty() && job_acked >= job_total {
                        job_active = false;
                        send(&tx, FromSerial::JobFinished { ok: true, msg: "Job finished".into() });
                    }
                } else {
                    let code = line.trim_start_matches("error:");
                    if line.starts_with("error") {
                        send(&tx, FromSerial::Rx(format!("{} {}", line, error_text(code))));
                    } else {
                        send(&tx, FromSerial::Rx(line));
                    }
                }
            } else if line.to_ascii_lowercase().starts_with("grbl") {
                pending.clear();
                if job_active {
                    // the board restarted by itself: its position and laser state are gone
                    job.clear();
                    job_active = false;
                    send(&tx, FromSerial::JobFinished { ok: false, msg: "The board restarted".into() });
                }
                send(&tx, FromSerial::Banner(line.clone()));
                send(&tx, FromSerial::Rx(line));
            } else if let Some(code) = line.strip_prefix("ALARM:") {
                let msg = format!("{} - {}", line, alarm_text(code));
                if job_active {
                    job.clear();
                    job_active = false;
                    send(&tx, FromSerial::JobFinished { ok: false, msg: msg.clone() });
                }
                send(&tx, FromSerial::Alarm(msg.clone()));
                send(&tx, FromSerial::Rx(msg));
            } else {
                send(&tx, FromSerial::Rx(line));
            }
        }
        if let Some(e) = lost {
            port = None;
            if job_active {
                job_active = false;
                send(&tx, FromSerial::JobFinished { ok: false, msg: "Connection lost".into() });
            }
            send(&tx, FromSerial::Lost(e));
            continue;
        }
        if manual.is_empty() && job.is_empty() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Start of the message when GRBL refused a line of the job.
pub const REJECTED: &str = "Stopped, line rejected:";

/// Stop right now: feed hold, then soft reset (which also turns the laser off).
fn halt(p: &mut dyn serialport::SerialPort) {
    let _ = write_robust(p, b"!");
    std::thread::sleep(Duration::from_millis(150));
    let _ = write_robust(p, &[0x18]);
}

/// Leave the machine safe before closing the port.
fn laser_off(p: &mut dyn serialport::SerialPort, job_active: bool) {
    if job_active {
        halt(p);
    } else {
        let _ = write_robust(p, b"M5\n");
    }
    let _ = p.flush();
    std::thread::sleep(Duration::from_millis(50));
}

/// How long a read waits for data before the loop goes on (writes have their own patience below).
const READ_TIMEOUT_MS: u64 = 10;
/// A write may take this long (USB adapters such as the CH340 sometimes stall for a moment).
const WRITE_PATIENCE: Duration = Duration::from_secs(5);
/// Read failures in a row before the connection counts as lost.
const READ_ERRORS_BEFORE_LOST: u32 = 5;

/// Errors that only mean "not yet": try again instead of disconnecting.
fn transient(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted)
}

/// Write every byte, waiting and retrying when the adapter is slow, instead of giving up after
/// the short read timeout. Only a lasting failure is reported.
pub fn write_robust(p: &mut dyn serialport::SerialPort, data: &[u8]) -> Result<(), String> {
    let start = Instant::now();
    let mut off = 0;
    let mut hard_errors = 0;
    while off < data.len() {
        match p.write(&data[off..]) {
            Ok(0) => std::thread::sleep(Duration::from_millis(2)),
            Ok(n) => {
                off += n;
                hard_errors = 0;
            }
            Err(e) if transient(&e) => std::thread::sleep(Duration::from_millis(2)),
            Err(e) => {
                hard_errors += 1;
                if hard_errors >= 3 {
                    return Err(e.to_string());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        if off < data.len() && start.elapsed() > WRITE_PATIENCE {
            return Err(format!("write timed out after {} s", WRITE_PATIENCE.as_secs()));
        }
    }
    Ok(())
}

fn clean_line(l: String) -> String {
    let mut s = l;
    if let Some(i) = s.find(';') {
        s.truncate(i);
    }
    // strip ( ) comments
    let mut out = String::new();
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// Checks against a pretend GRBL board on the other end of a pair of linked ports.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use serialport::{SerialPort, TTYPort};
    use std::sync::{Arc, Mutex};

    struct Board {
        /// Everything the board received, one entry per line or realtime byte.
        log: Arc<Mutex<Vec<String>>>,
        /// Text the board sends by itself (for example a restart greeting).
        say: Sender<String>,
        tx: Sender<ToSerial>,
        rx: Receiver<FromSerial>,
    }

    /// The board answers "ok" to every line, or "error:20" to lines that contain BAD.
    fn board(ms_per_line: u64) -> Board {
        let (mut master, slave) = TTYPort::pair().unwrap();
        let name = slave.name().unwrap();
        drop(slave); // the app opens it
        master.set_timeout(Duration::from_millis(5)).unwrap();
        let log = Arc::new(Mutex::new(vec![]));
        let l2 = log.clone();
        let (say, say_rx) = channel::<String>();
        std::thread::spawn(move || {
            let mut line = String::new();
            let mut todo: VecDeque<String> = VecDeque::new();
            let mut next = Instant::now();
            loop {
                match say_rx.try_recv() {
                    Ok(s) => drop(master.write_all(s.as_bytes())),
                    Err(TryRecvError::Disconnected) => return,
                    _ => {}
                }
                let mut b = [0u8; 256];
                let n = master.read(&mut b).unwrap_or_else(|_| {
                    std::thread::sleep(Duration::from_millis(1));
                    0
                });
                for c in &b[..n] {
                    match c {
                        b'?' => drop(master.write_all(b"<Idle|MPos:0.000,0.000,0.000|FS:0,0>\r\n")),
                        b'!' => l2.lock().unwrap().push("!".into()),
                        0x18 => {
                            l2.lock().unwrap().push("RESET".into());
                            todo.clear();
                            line.clear();
                            let _ = master.write_all(b"\r\nGrbl 1.1h ['$' for help]\r\n");
                        }
                        b'\n' => {
                            let s = std::mem::take(&mut line).trim().to_string();
                            if !s.is_empty() {
                                l2.lock().unwrap().push(s.clone());
                                todo.push_back(s);
                            }
                        }
                        c => line.push(*c as char),
                    }
                }
                if Instant::now() >= next {
                    if let Some(s) = todo.pop_front() {
                        let _ = master.write_all(if s.contains("BAD") { b"error:20\r\n" } else { b"ok\r\n" });
                        next = Instant::now() + Duration::from_millis(ms_per_line);
                    }
                }
            }
        });
        let (tx, rx) = spawn(eframe::egui::Context::default());
        tx.send(ToSerial::Connect { port: name, baud: 115200 }).unwrap();
        let b = Board { log, say, tx, rx };
        match b.wait(|e| matches!(e, FromSerial::Connected(_) | FromSerial::Disconnected(_))) {
            Some(FromSerial::Connected(_)) => {}
            Some(FromSerial::Disconnected(e)) => panic!("did not connect: {e:?}"),
            _ => panic!("did not connect: no answer"),
        }
        b
    }

    impl Board {
        fn wait(&self, f: impl Fn(&FromSerial) -> bool) -> Option<FromSerial> {
            let end = Instant::now() + Duration::from_secs(3);
            while let Some(left) = end.checked_duration_since(Instant::now()) {
                match self.rx.recv_timeout(left) {
                    Ok(e) if f(&e) => return Some(e),
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            None
        }
        fn log(&self) -> Vec<String> {
            self.log.lock().unwrap().clone()
        }
        fn job(&self, n: usize) {
            self.tx.send(ToSerial::Job((0..n).map(|i| format!("G1 X{i}")).collect())).unwrap();
        }
        /// Job lines received after the first reset.
        fn lines_after_reset(&self) -> usize {
            let l = self.log();
            let i = l.iter().position(|s| s == "RESET").expect("no reset was sent");
            l[i..].iter().filter(|s| s.starts_with("G1")).count()
        }
    }

    fn pause(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    #[test]
    fn picks_the_right_port() {
        let port = |name: &str, chip| PortEntry { name: name.into(), desc: String::new(), chip };
        let cp = port("COM5", chip_name(0x10C4, 0xEA60));
        let ft = port("COM6", chip_name(0x0403, 0x6001));
        let ch = port("COM7", chip_name(0x1A86, 0x7523));
        let other = port("COM1", None);
        assert_eq!(pick_port(&[], ""), None);
        assert_eq!(pick_port(&[other.clone()], ""), None);
        for vid in [0x10C4, 0x0403, 0x0483, 0x303A, 0x2341] {
            assert_eq!(pick_port(&[other.clone(), port("COM9", chip_name(vid, 1))], "").as_deref(), Some("COM9"));
        }
        assert_eq!(pick_port(&[cp.clone(), ft.clone()], ""), None);
        assert_eq!(pick_port(&[cp.clone(), ft.clone()], "COM6").as_deref(), Some("COM6"));
        assert_eq!(pick_port(&[cp, ft, ch], "").as_deref(), Some("COM7"));
    }

    #[test]
    fn reads_the_driver_check() {
        let d = parse_usb_line("CP2102 USB to UART Bridge Controller|28|10C4\r").unwrap();
        assert_eq!((d.name.as_str(), d.code, d.driver), ("CP2102 USB to UART Bridge Controller", 28, UsbDriver::Cp210x));
        assert_eq!(parse_usb_line("USB-SERIAL CH340 (COM3)|0|1A86").unwrap().driver, UsbDriver::Ch340);
        assert_eq!(parse_usb_line("|28|0403").unwrap().name, "USB");
        assert_eq!(parse_usb_line("x|0|FFFF"), None);
        assert_eq!(parse_usb_line(""), None);
    }

    #[test]
    fn a_normal_job_finishes() {
        let b = board(0);
        b.job(300);
        assert!(matches!(b.wait(|e| matches!(e, FromSerial::JobFinished { .. })), Some(FromSerial::JobFinished { ok: true, .. })));
        assert_eq!(b.log().iter().filter(|l| l.starts_with("G1")).count(), 300);
        assert!(!b.log().contains(&"RESET".to_string()));
    }

    #[test]
    fn disconnecting_turns_the_laser_off() {
        let b = board(0);
        b.tx.send(ToSerial::Line("M3 S10".into())).unwrap();
        b.tx.send(ToSerial::Line("G1 F1000".into())).unwrap();
        pause(200);
        b.tx.send(ToSerial::Disconnect).unwrap();
        assert!(b.wait(|e| matches!(e, FromSerial::Disconnected(_))).is_some());
        pause(200);
        assert_eq!(b.log().last().map(|s| s.as_str()), Some("M5"), "{:?}", b.log());
    }

    #[test]
    fn disconnecting_stops_a_running_job() {
        let b = board(20);
        b.job(200);
        pause(300);
        b.tx.send(ToSerial::Disconnect).unwrap();
        assert!(b.wait(|e| matches!(e, FromSerial::JobFinished { ok: false, .. })).is_some());
        pause(400);
        assert_eq!(b.lines_after_reset(), 0);
    }

    #[test]
    fn a_console_reset_cancels_the_job() {
        let b = board(20);
        b.job(200);
        pause(300);
        b.tx.send(ToSerial::Realtime(0x18)).unwrap();
        pause(600);
        assert_eq!(b.lines_after_reset(), 0, "the old job kept being sent");
        assert!(b.wait(|e| matches!(e, FromSerial::JobFinished { ok: false, .. })).is_some());
    }

    #[test]
    fn a_rejected_line_stops_the_job() {
        let b = board(20);
        let mut lines: Vec<String> = (0..200).map(|i| format!("G1 X{i}")).collect();
        lines[5] = "BAD1".into();
        b.tx.send(ToSerial::Job(lines)).unwrap();
        match b.wait(|e| matches!(e, FromSerial::JobFinished { .. })) {
            Some(FromSerial::JobFinished { ok, msg }) => assert!(!ok && msg.contains("BAD1") && msg.contains("error:20"), "{msg}"),
            _ => panic!("the job was not stopped"),
        }
        pause(300);
        assert_eq!(b.lines_after_reset(), 0);
    }

    #[test]
    fn a_board_restart_stops_the_job() {
        let b = board(20);
        b.job(200);
        pause(300);
        let sent = b.log().len();
        b.say.send("\r\nGrbl 1.1h ['$' for help]\r\n".into()).unwrap();
        assert!(b.wait(|e| matches!(e, FromSerial::JobFinished { ok: false, .. })).is_some());
        pause(400);
        // what was already on its way may still arrive, but no more than one buffer
        assert!(b.log().len() <= sent + 30, "{} -> {}", sent, b.log().len());
    }
}
