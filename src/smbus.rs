//! SMBus access on Windows through PawnIO (https://pawnio.eu).
//!
//! PawnIO is a signed kernel driver that only runs signed modules.
//! AMD chipsets (e.g. B550) use the "SmbusPIIX4.bin" module.
//! Requirements:
//!   - PawnIO installed (ships PawnIOLib.dll)
//!   - SmbusPIIX4.bin next to lumen.exe
//!   - lumen running as admin
//!
//! Every access goes through the system-wide SMBus mutex so we don't step on
//! other tools (HWiNFO, OpenRGB, ...).

use anyhow::{anyhow, Context, Result};
use std::ffi::c_void;
use windows::core::{s, w, PCSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

type RawHandle = *mut c_void;
type FnOpen = unsafe extern "system" fn(*mut RawHandle) -> i32;
type FnLoad = unsafe extern "system" fn(RawHandle, *const u8, usize) -> i32;
type FnExecute = unsafe extern "system" fn(
    RawHandle,
    *const u8, // function name (C string)
    *const u64,
    usize,
    *mut u64,
    usize,
    *mut usize,
) -> i32;
type FnClose = unsafe extern "system" fn(RawHandle) -> i32;

struct Lib {
    open: FnOpen,
    load: FnLoad,
    execute: FnExecute,
    close: FnClose,
}

fn load_lib() -> Result<Lib> {
    unsafe {
        let module: HMODULE = LoadLibraryW(w!("C:\\Program Files\\PawnIO\\PawnIOLib.dll"))
            .or_else(|_| LoadLibraryW(w!("PawnIOLib.dll")))
            .map_err(|_| anyhow!("PawnIO isn't installed (PawnIOLib.dll missing)"))?;
        let get = |name: PCSTR| {
            GetProcAddress(module, name).ok_or_else(|| anyhow!("PawnIOLib.dll is too old"))
        };
        Ok(Lib {
            open: std::mem::transmute(get(s!("pawnio_open"))?),
            load: std::mem::transmute(get(s!("pawnio_load"))?),
            execute: std::mem::transmute(get(s!("pawnio_execute"))?),
            close: std::mem::transmute(get(s!("pawnio_close"))?),
        })
    }
}

pub struct Smbus {
    lib: Lib,
    handle: RawHandle,
    mutex: Option<HANDLE>,
}

impl Smbus {
    /// Opens the AMD SMBus (PIIX4). Port 0 is the one the RAM sticks are on.
    pub fn open_piix4(port: u64) -> Result<Smbus> {
        let lib = load_lib()?;
        let exe = std::env::current_exe()?;
        let module_path = exe.with_file_name("SmbusPIIX4.bin");
        let blob = std::fs::read(&module_path).with_context(|| {
            format!(
                "{} fehlt (aus den PawnIO.Modules-Releases herunterladen)",
                module_path.display()
            )
        })?;

        let mut handle: RawHandle = std::ptr::null_mut();
        let hr = unsafe { (lib.open)(&mut handle) };
        if hr < 0 {
            return Err(anyhow!(
                "couldn't open PawnIO (error {hr:#X}). Is lumen running as admin?"
            ));
        }
        let mut bus = Smbus {
            lib,
            handle,
            mutex: None,
        };

        let hr = unsafe { (bus.lib.load)(bus.handle, blob.as_ptr(), blob.len()) };
        if hr < 0 {
            return Err(anyhow!("SmbusPIIX4.bin wasn't loaded (error {hr:#X})"));
        }
        // port_sel returns the previous port and needs an output buffer for it.
        // If it still fails, port 0 is usually already active, so just carry on.
        let mut prev = [0u64; 1];
        if let Err(e) = bus.exec("ioctl_piix4_port_sel\0", &[port], &mut prev) {
            crate::log!("note: {e:#}, trying the default port");
        }
        bus.mutex =
            unsafe { CreateMutexW(None, false, w!("Global\\Access_SMBUS.HTP.Method")) }.ok();
        Ok(bus)
    }

    fn exec(&self, name: &str, input: &[u64], output: &mut [u64]) -> Result<usize> {
        debug_assert!(name.ends_with('\0'));
        let mut returned = 0usize;
        let hr = unsafe {
            (self.lib.execute)(
                self.handle,
                name.as_ptr(),
                input.as_ptr(),
                input.len(),
                if output.is_empty() {
                    std::ptr::null_mut()
                } else {
                    output.as_mut_ptr()
                },
                output.len(),
                &mut returned,
            )
        };
        if hr < 0 {
            return Err(anyhow!(
                "{} fehlgeschlagen ({hr:#X})",
                name.trim_end_matches('\0')
            ));
        }
        Ok(returned)
    }

    /// Runs `f` with the SMBus locked (system-wide mutex).
    pub fn locked<T>(&self, f: impl FnOnce(&Self) -> Result<T>) -> Result<T> {
        if let Some(m) = self.mutex {
            let r = unsafe { WaitForSingleObject(m, 500) };
            if r.0 == 0x102 {
                return Err(anyhow!("SMBus is busy, another program is using it"));
            }
        }
        let result = f(self);
        if let Some(m) = self.mutex {
            let _ = unsafe { ReleaseMutex(m) };
        }
        result
    }

    pub fn read_byte_data(&self, addr: u8, reg: u8) -> Result<u8> {
        let mut out = [0u64; 1];
        self.exec(
            "ioctl_piix4_read_byte_data\0",
            &[addr as u64, reg as u64],
            &mut out,
        )?;
        Ok(out[0] as u8)
    }

    pub fn write_byte_data(&self, addr: u8, reg: u8, value: u8) -> Result<()> {
        self.exec(
            "ioctl_piix4_write_byte_data\0",
            &[addr as u64, reg as u64, value as u64],
            &mut [],
        )?;
        Ok(())
    }
}

impl Drop for Smbus {
    fn drop(&mut self) {
        unsafe {
            (self.lib.close)(self.handle);
            if let Some(m) = self.mutex.take() {
                let _ = CloseHandle(m);
            }
        }
    }
}
