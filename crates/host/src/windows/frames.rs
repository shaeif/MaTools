//! Raw frames through Npcap's `wpcap.dll`, loaded when first needed from
//! where Npcap installs it (`System32\Npcap`), so MaTools runs without it.

use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use tokio::sync::mpsc;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::core::{HSTRING, PCSTR};

use super::WindowsHost;
use crate::frames::{Capture, DISCOVERY_DESTINATIONS, Frames};

/// Bytes kept of each frame; announcements are well under this.
const SNAPSHOT: c_int = 4096;
/// How long a read waits before checking whether to stop, in ms.
const READ_TIMEOUT_MS: c_int = 250;
const ERRBUF_SIZE: usize = 256;
const NETMASK_UNKNOWN: c_uint = 0xFFFF_FFFF;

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

type Handle = *mut c_void;

type OpenLive = unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, *mut c_char) -> Handle;
type NextEx = unsafe extern "C" fn(Handle, *mut *const PacketHeader, *mut *const u8) -> c_int;
type Compile = unsafe extern "C" fn(Handle, *mut BpfProgram, *const c_char, c_int, c_uint) -> c_int;
type SetFilter = unsafe extern "C" fn(Handle, *mut BpfProgram) -> c_int;
type FreeCode = unsafe extern "C" fn(*mut BpfProgram);
type SendPacket = unsafe extern "C" fn(Handle, *const u8, c_int) -> c_int;
type GetError = unsafe extern "C" fn(Handle) -> *const c_char;
type Close = unsafe extern "C" fn(Handle);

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
    fn adapter(adapter_id: &str) -> io::Result<Open> {
        let pcap = pcap().ok_or_else(missing)?;
        let device = CString::new(format!("\\Device\\NPF_{adapter_id}"))
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad adapter id"))?;
        let mut error = [0 as c_char; ERRBUF_SIZE];
        let handle = unsafe {
            (pcap.open_live)(
                device.as_ptr(),
                SNAPSHOT,
                1,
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
        let expression = CString::new(expression).expect("no NUL");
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
                return Err(self.error());
            }
            let set = (self.pcap.set_filter)(self.handle, &mut program);
            (self.pcap.free_code)(&mut program);
            if set != 0 {
                return Err(self.error());
            }
        }
        Ok(())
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

impl Frames for WindowsHost {
    fn npcap_installed(&self) -> bool {
        pcap().is_some()
    }

    fn capture_frames(&self, adapter_id: &str) -> io::Result<Capture> {
        let open = Open::adapter(adapter_id)?;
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
        let open = Open::adapter(adapter_id)?;
        let length = c_int::try_from(frame.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "frame too long"))?;
        if unsafe { (open.pcap.send_packet)(open.handle, frame.as_ptr(), length) } != 0 {
            return Err(open.error());
        }
        Ok(())
    }
}
