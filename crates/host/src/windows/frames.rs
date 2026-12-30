//! Raw frames through Npcap's `wpcap.dll`, loaded when first needed from
//! where Npcap installs it (`System32\Npcap`), so MaTools runs without it.

use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::sync::mpsc;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::core::{HSTRING, PCSTR};

use super::WindowsHost;
use crate::frames::{
    Capture, CaptureDevice, CaptureOptions, CapturedPacket, DISCOVERY_DESTINATIONS, Frames,
    PacketCapture,
};

/// Bytes kept of each frame; announcements are well under this.
const SNAPSHOT: c_int = 4096;
/// Enough for the biggest packets there are.
const WHOLE: c_int = 262_144;
/// How long a read waits before checking whether to stop, in ms.
const READ_TIMEOUT_MS: c_int = 250;
const ERRBUF_SIZE: usize = 256;
const NETMASK_UNKNOWN: c_uint = 0xFFFF_FFFF;
/// What Npcap's names for adapters start with, before the adapter's id.
const DEVICE_PREFIX: &str = r"\Device\NPF_";
/// The id of the interface for traffic between programs on this PC.
const LOOPBACK: &str = "Loopback";
/// How much Npcap holds for Packet Capture while MaTools is busy.
const PACKET_BUFFER: c_int = 32 * 1024 * 1024;
/// How much is read from that at once. With the usual 256 KB, a burst of big
/// packets comes in a few at a time, each read waiting for its timeout.
const READ_AT_ONCE: c_int = 8 * 1024 * 1024;
/// Packets are handed on this often, or once they take this many bytes.
const HAND_ON_EVERY: Duration = Duration::from_millis(200);
const HAND_ON_BYTES: usize = 4 * 1024 * 1024;
/// How long, once stopped, packets caught before that are still read.
const CATCH_UP: Duration = Duration::from_secs(2);
/// Packets are read up to about this long after they were caught, so how far
/// Npcap's clock is behind is only known this well.
const CLOCK_SLACK_US: i64 = 500_000;
/// How long after stopping packets may still be on their way through Npcap.
const ON_THE_WAY: Duration = Duration::from_millis(50);

const FLAG_LOOPBACK: c_uint = 0x01;
const FLAG_STATUS: c_uint = 0x30;
const FLAG_CONNECTED: c_uint = 0x10;

#[repr(C)]
struct PacketHeader {
    seconds: i32,
    microseconds: i32,
    captured: u32,
    length: u32,
}

#[repr(C)]
struct BpfProgram {
    length: c_uint,
    instructions: *mut c_void,
}

#[repr(C)]
struct Device {
    next: *mut Device,
    name: *const c_char,
    description: *const c_char,
    addresses: *mut c_void,
    flags: c_uint,
}

/// `pcap_stat`, with room for the fields WinPcap added.
#[repr(C)]
#[derive(Default)]
struct Statistics {
    received: c_uint,
    dropped: c_uint,
    dropped_by_interface: c_uint,
    more: [c_uint; 5],
}

type Handle = *mut c_void;

type OpenLive = unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, *mut c_char) -> Handle;
type NextEx = unsafe extern "C" fn(Handle, *mut *const PacketHeader, *mut *const u8) -> c_int;
type Compile = unsafe extern "C" fn(Handle, *mut BpfProgram, *const c_char, c_int, c_uint) -> c_int;
type SetFilter = unsafe extern "C" fn(Handle, *mut BpfProgram) -> c_int;
type FreeCode = unsafe extern "C" fn(*mut BpfProgram);
type SendPacket = unsafe extern "C" fn(Handle, *const u8, c_int) -> c_int;
type GetError = unsafe extern "C" fn(Handle) -> *const c_char;
type Close = unsafe extern "C" fn(Handle);
type FindDevices = unsafe extern "C" fn(*mut *mut Device, *mut c_char) -> c_int;
type FreeDevices = unsafe extern "C" fn(*mut Device);
type SetBuffer = unsafe extern "C" fn(Handle, c_int) -> c_int;
type LinkType = unsafe extern "C" fn(Handle) -> c_int;
type Stats = unsafe extern "C" fn(Handle, *mut Statistics) -> c_int;
type OfflineFilter =
    unsafe extern "C" fn(*const BpfProgram, *const PacketHeader, *const u8) -> c_int;

/// The `wpcap.dll` functions MaTools uses.
struct Pcap {
    open_live: OpenLive,
    next_ex: NextEx,
    compile: Compile,
    set_filter: SetFilter,
    free_code: FreeCode,
    send_packet: SendPacket,
    get_error: GetError,
    close: Close,
    find_devices: FindDevices,
    free_devices: FreeDevices,
    set_buffer: SetBuffer,
    set_user_buffer: SetBuffer,
    link_type: LinkType,
    stats: Stats,
    offline_filter: OfflineFilter,
}

fn pcap() -> Option<&'static Pcap> {
    static PCAP: OnceLock<Option<Pcap>> = OnceLock::new();
    PCAP.get_or_init(|| unsafe { load() }).as_ref()
}

/// Loads `System32\Npcap\wpcap.dll` (and, beside it, `Packet.dll`). The
/// library stays loaded.
unsafe fn load() -> Option<Pcap> {
    let mut buffer = [0u16; 260];
    let length = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    if length == 0 || length >= buffer.len() {
        return None;
    }
    let path = format!(
        "{}\\Npcap\\wpcap.dll",
        String::from_utf16_lossy(&buffer[..length])
    );
    let library =
        unsafe { LoadLibraryExW(&HSTRING::from(path), None, LOAD_WITH_ALTERED_SEARCH_PATH) }
            .ok()?;
    macro_rules! function {
        ($name:literal, $kind:ty) => {{
            let address = unsafe { GetProcAddress(library, PCSTR(concat!($name, "\0").as_ptr())) }?;
            // SAFETY: the signatures above are libpcap's.
            unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, $kind>(address) }
        }};
    }
    Some(Pcap {
        open_live: function!("pcap_open_live", OpenLive),
        next_ex: function!("pcap_next_ex", NextEx),
        compile: function!("pcap_compile", Compile),
        set_filter: function!("pcap_setfilter", SetFilter),
        free_code: function!("pcap_freecode", FreeCode),
        send_packet: function!("pcap_sendpacket", SendPacket),
        get_error: function!("pcap_geterr", GetError),
        close: function!("pcap_close", Close),
        find_devices: function!("pcap_findalldevs", FindDevices),
        free_devices: function!("pcap_freealldevs", FreeDevices),
        set_buffer: function!("pcap_setbuff", SetBuffer),
        set_user_buffer: function!("pcap_setuserbuffer", SetBuffer),
        link_type: function!("pcap_datalink", LinkType),
        stats: function!("pcap_stats", Stats),
        offline_filter: function!("pcap_offline_filter", OfflineFilter),
    })
}

fn missing() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, "Npcap is not installed")
}

/// An open adapter; closed when dropped.
struct Open {
    pcap: &'static Pcap,
    handle: Handle,
}

// SAFETY: a pcap handle may be used from another thread, one at a time;
// each `Open` is used by one thread only.
unsafe impl Send for Open {}

impl Open {
    fn adapter(adapter_id: &str, snapshot: c_int, promiscuous: bool) -> io::Result<Open> {
        let pcap = pcap().ok_or_else(missing)?;
        let device = CString::new(format!("{DEVICE_PREFIX}{adapter_id}"))
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad adapter id"))?;
        let mut error = [0 as c_char; ERRBUF_SIZE];
        let handle = unsafe {
            (pcap.open_live)(
                device.as_ptr(),
                snapshot,
                c_int::from(promiscuous),
                READ_TIMEOUT_MS,
                error.as_mut_ptr(),
            )
        };
        if handle.is_null() {
            let text = unsafe { CStr::from_ptr(error.as_ptr()) }.to_string_lossy();
            return Err(io::Error::other(format!(
                "Npcap could not open the adapter: {text}"
            )));
        }
        Ok(Open { pcap, handle })
    }

    fn error(&self) -> io::Error {
        let text = unsafe { CStr::from_ptr((self.pcap.get_error)(self.handle)) };
        io::Error::other(text.to_string_lossy().into_owned())
    }

    /// Lets only frames to the discovery destinations through.
    fn filter_discovery(&self) -> io::Result<()> {
        let expression = DISCOVERY_DESTINATIONS
            .iter()
            .map(|mac| {
                let text: Vec<String> = mac.iter().map(|b| format!("{b:02x}")).collect();
                format!("ether dst {}", text.join(":"))
            })
            .collect::<Vec<_>>()
            .join(" or ");
        self.filter(&expression)
    }

    /// Lets only what `expression` (tcpdump's filter language) describes
    /// through.
    fn filter(&self, expression: &str) -> io::Result<()> {
        let mut program = self.compile(expression)?;
        if unsafe { (self.pcap.set_filter)(self.handle, &mut program.0) } != 0 {
            return Err(self.error());
        }
        Ok(())
    }

    fn compile(&self, expression: &str) -> io::Result<Program> {
        let invalid = |text: String| io::Error::new(io::ErrorKind::InvalidInput, text);
        let expression = CString::new(expression).map_err(|_| invalid("not text".into()))?;
        let mut program = BpfProgram {
            length: 0,
            instructions: std::ptr::null_mut(),
        };
        unsafe {
            if (self.pcap.compile)(
                self.handle,
                &mut program,
                expression.as_ptr(),
                1,
                NETMASK_UNKNOWN,
            ) != 0
            {
                return Err(invalid(self.error().to_string()));
            }
        }
        Ok(Program(program, self.pcap))
    }
}

/// A compiled filter.
struct Program(BpfProgram, &'static Pcap);

// SAFETY: it owns its instructions, and is used by one thread at a time.
unsafe impl Send for Program {}

impl Program {
    /// Whether the filter lets a packet, as just read, through.
    ///
    /// # Safety
    /// `header` and `data` must be from `pcap_next_ex`, before the next read.
    unsafe fn lets_through(&self, header: *const PacketHeader, data: *const u8) -> bool {
        unsafe { (self.1.offline_filter)(&self.0, header, data) != 0 }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        unsafe { (self.1.free_code)(&mut self.0) };
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe { (self.pcap.close)(self.handle) };
    }
}

/// Stops the capture thread when dropped.
struct Stop(Arc<AtomicBool>);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

fn now_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |now| now.as_micros() as u64)
}

/// Notes when a packet capture was stopped, when dropped.
struct StopNow(Arc<AtomicU64>);

impl Drop for StopNow {
    fn drop(&mut self) {
        self.0.store(now_us(), Ordering::SeqCst);
    }
}

impl Frames for WindowsHost {
    fn npcap_installed(&self) -> bool {
        pcap().is_some()
    }

    fn capture_frames(&self, adapter_id: &str) -> io::Result<Capture> {
        let open = Open::adapter(adapter_id, SNAPSHOT, true)?;
        open.filter_discovery()?;
        let stop = Arc::new(AtomicBool::new(false));
        let (sender, frames) = mpsc::channel(256);
        let stopping = stop.clone();
        std::thread::Builder::new()
            .name("matools-capture".into())
            .spawn(move || {
                let open = open;
                while !stopping.load(Ordering::SeqCst) {
                    let mut header: *const PacketHeader = std::ptr::null();
                    let mut data: *const u8 = std::ptr::null();
                    let read = unsafe { (open.pcap.next_ex)(open.handle, &mut header, &mut data) };
                    match read {
                        1 => {
                            // SAFETY: valid until the next read.
                            let frame = unsafe {
                                std::slice::from_raw_parts(data, (*header).captured as usize)
                            }
                            .to_vec();
                            if sender.blocking_send(frame).is_err() {
                                break;
                            }
                        }
                        0 => {}
                        _ => break,
                    }
                }
            })?;
        Ok(Capture::new(frames, Box::new(Stop(stop))))
    }

    fn send_frame(&self, adapter_id: &str, frame: &[u8]) -> io::Result<()> {
        let open = Open::adapter(adapter_id, SNAPSHOT, true)?;
        let length = c_int::try_from(frame.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "frame too long"))?;
        if unsafe { (open.pcap.send_packet)(open.handle, frame.as_ptr(), length) } != 0 {
            return Err(open.error());
        }
        Ok(())
    }

    fn capture_devices(&self) -> io::Result<Vec<CaptureDevice>> {
        let pcap = pcap().ok_or_else(missing)?;
        let mut first: *mut Device = std::ptr::null_mut();
        let mut error = [0 as c_char; ERRBUF_SIZE];
        if unsafe { (pcap.find_devices)(&mut first, error.as_mut_ptr()) } != 0 {
            return Err(io::Error::other(text(error.as_ptr())));
        }
        let mut devices = Vec::new();
        let mut next = first;
        // SAFETY: a list Npcap made, ending in null, freed below.
        while let Some(device) = unsafe { next.as_ref() } {
            next = device.next;
            if let Some(id) = text(device.name).strip_prefix(DEVICE_PREFIX) {
                devices.push(CaptureDevice {
                    id: id.to_string(),
                    description: text(device.description),
                    loopback: device.flags & FLAG_LOOPBACK != 0,
                    connected: device.flags & FLAG_STATUS == FLAG_CONNECTED,
                });
            }
        }
        unsafe { (pcap.free_devices)(first) };
        Ok(devices)
    }

    fn capture_packets(
        &self,
        device_id: &str,
        options: &CaptureOptions,
    ) -> io::Result<PacketCapture> {
        let snapshot = c_int::try_from(options.snapshot)
            .map_err(|_| io::Error::other("too many bytes per packet"))?;
        // On loopback Npcap's driver turns away big packets that filters by
        // port should let through (seen with 1.83), so those are filtered
        // here, which needs them whole.
        let filter_here = device_id == LOOPBACK && !options.filter.is_empty();
        let whole = if filter_here { WHOLE } else { snapshot };
        let open = Open::adapter(device_id, whole, options.promiscuous)?;
        // Without the bigger buffers more may be missed, which is counted.
        unsafe {
            (open.pcap.set_buffer)(open.handle, PACKET_BUFFER);
            (open.pcap.set_user_buffer)(open.handle, READ_AT_ONCE);
        }
        let filter = if filter_here {
            Some(open.compile(&options.filter)?)
        } else {
            open.filter(&options.filter)?;
            None
        };
        let keep = options.snapshot as usize;
        let link_type = unsafe { (open.pcap.link_type)(open.handle) };
        let stopped_us = Arc::new(AtomicU64::new(0));
        let dropped = Arc::new(AtomicU64::new(0));
        let (sender, packets) = mpsc::channel(8);
        let capture = PacketCapture::new(
            link_type,
            packets,
            dropped.clone(),
            Box::new(StopNow(stopped_us.clone())),
        );
        std::thread::Builder::new()
            .name("matools-packets".into())
            .spawn(move || {
                let open = open;
                read_packets(&open, filter.as_ref(), keep, &stopped_us, &dropped, &sender);
            })?;
        Ok(capture)
    }
}

/// Hands packets on in batches until told to stop, or reading fails: those
/// `filter` lets through, and the first `keep` bytes of each. `stopped_us`
/// is when it was stopped, 0 until then: what Npcap caught before that is
/// still read, as it can hold a good deal.
fn read_packets(
    open: &Open,
    filter: Option<&Program>,
    keep: usize,
    stopped_us: &AtomicU64,
    dropped: &AtomicU64,
    sender: &mpsc::Sender<Vec<CapturedPacket>>,
) {
    let mut batch = Vec::new();
    let mut bytes = 0;
    let mut handed_on = Instant::now();
    let mut catching_up: Option<Instant> = None;
    // Npcap's clock drifts from the PC's: the least a packet was behind when
    // it was read, before stopping.
    let mut behind_us: Option<i64> = None;
    loop {
        let mut header: *const PacketHeader = std::ptr::null();
        let mut data: *const u8 = std::ptr::null();
        let read = unsafe { (open.pcap.next_ex)(open.handle, &mut header, &mut data) };
        let mut caught_up = false;
        if read == 1 {
            // SAFETY: both are valid until the next read.
            let packet = unsafe { &*header };
            // Unsigned: past 2038 the seconds don't fit an i32.
            let time_us = u64::from(packet.seconds as u32) * 1_000_000
                + u64::from(packet.microseconds as u32);
            let stopped = stopped_us.load(Ordering::SeqCst);
            if stopped == 0 {
                let behind = now_us() as i64 - time_us as i64;
                behind_us = Some(behind_us.map_or(behind, |least| least.min(behind)));
            } else if let Some(behind) = behind_us {
                caught_up = time_us as i64 + behind > stopped as i64 + CLOCK_SLACK_US;
            }
            if !caught_up && filter.is_none_or(|f| unsafe { f.lets_through(header, data) }) {
                let kept = (packet.captured as usize).min(keep);
                bytes += kept;
                batch.push(CapturedPacket {
                    time_us,
                    length: packet.length,
                    // SAFETY: as above.
                    data: unsafe { std::slice::from_raw_parts(data, kept) }.to_vec(),
                });
            }
        }
        if stopped_us.load(Ordering::SeqCst) != 0 {
            let since = *catching_up.get_or_insert_with(Instant::now);
            // Nothing left to read, too, means it has caught up.
            if read == 0 && since.elapsed() < ON_THE_WAY {
                // An empty read can come back at once.
                std::thread::sleep(Duration::from_millis(5));
            } else {
                caught_up |= read == 0 || since.elapsed() >= CATCH_UP;
            }
        }
        let ending = !matches!(read, 0 | 1) || caught_up;
        if ending || read == 0 || bytes >= HAND_ON_BYTES || handed_on.elapsed() >= HAND_ON_EVERY {
            let mut statistics = Statistics::default();
            if unsafe { (open.pcap.stats)(open.handle, &mut statistics) } == 0 {
                dropped.store(u64::from(statistics.dropped), Ordering::Relaxed);
            }
            if !batch.is_empty() && sender.blocking_send(std::mem::take(&mut batch)).is_err() {
                return;
            }
            bytes = 0;
            handed_on = Instant::now();
        }
        if ending {
            return;
        }
    }
}

/// Text from Npcap; empty for null.
fn text(from: *const c_char) -> String {
    if from.is_null() {
        return String::new();
    }
    // SAFETY: Npcap's strings end in NUL.
    unsafe { CStr::from_ptr(from) }
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(filter: &str) -> CaptureOptions {
        CaptureOptions {
            filter: filter.into(),
            promiscuous: false,
            snapshot: 262_144,
        }
    }

    /// Needs Npcap. Only looks at what this test sends itself.
    #[tokio::test]
    #[ignore = "needs Npcap"]
    async fn captures_what_the_filter_lets_through_on_loopback() {
        let host = WindowsHost::new();
        let devices = host.capture_devices().unwrap();
        assert!(devices.iter().any(|d| d.id == "Loopback" && d.loopback));

        let receiver = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = receiver.local_addr().unwrap().port();
        let mut capture = host
            .capture_packets("Loopback", &options(&format!("udp dst port {port}")))
            .unwrap();
        let sender = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        for text in ["one", "two"] {
            sender
                .send_to(text.as_bytes(), ("127.0.0.1", port))
                .unwrap();
        }
        // To another port: must not show up.
        sender
            .send_to(b"three", sender.local_addr().unwrap())
            .unwrap();

        let mut seen = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(2), async {
            while let Some(batch) = capture.next().await {
                seen.extend(batch);
            }
        })
        .await;
        capture.stop();
        while let Some(batch) = capture.next().await {
            seen.extend(batch);
        }

        assert_eq!(capture.link_type, 0);
        assert_eq!(seen.len(), 2);
        assert!(seen[0].data.ends_with(b"one") && seen[1].data.ends_with(b"two"));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap();
        assert!((now.as_micros() as u64).abs_diff(seen[0].time_us) < 60_000_000);
        assert_eq!(capture.dropped(), 0);
    }

    /// Npcap's driver loses some of these when it filters them.
    #[tokio::test]
    #[ignore = "needs Npcap"]
    async fn a_port_filter_on_loopback_keeps_big_packets() {
        use std::io::{Read, Write};
        const SENT: usize = 5_000_000;
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let mut capture = WindowsHost::new()
            .capture_packets(
                "Loopback",
                &CaptureOptions {
                    snapshot: 60,
                    ..options(&format!("tcp src port {port}"))
                },
            )
            .unwrap();
        std::thread::spawn(move || {
            let (mut connection, _) = server.accept().unwrap();
            connection.write_all(&vec![7; SENT]).unwrap();
        });
        let mut received = Vec::new();
        std::net::TcpStream::connect(("127.0.0.1", port))
            .unwrap()
            .read_to_end(&mut received)
            .unwrap();
        // Stopped at once: what was caught until now still counts.
        capture.stop();
        let mut seen = 0;
        while let Some(batch) = capture.next().await {
            for packet in batch {
                assert!(packet.data.len() <= 60);
                // The address family, then the IP and TCP headers.
                let tcp = 4 + 20 + usize::from(packet.data[36] >> 4) * 4;
                seen += packet.length as usize - tcp;
            }
        }
        assert_eq!(received.len(), SENT);
        assert_eq!(seen, SENT);
    }

    #[test]
    #[ignore = "needs Npcap"]
    fn says_what_is_wrong_with_a_filter() {
        let Err(error) = WindowsHost::new().capture_packets("Loopback", &options("port port"))
        else {
            panic!("it was accepted");
        };
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("syntax error"), "{error}");
    }
}
