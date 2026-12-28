/*
 * SpellForceFix - Runtime proxy mod for SpellForce 3
 * Copyright (C) 2026 alexhcx
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 *
 * Contact: ale.df.hc@gmail.com
 */

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::panic::PanicInfo;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[no_mangle]
pub static _fltused: i32 = 0;

// ============================================================================
// Minimal CRT memory intrinsics (no_std + /NODEFAULTLIB)
// ============================================================================
#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    let d = dst as *mut u8;
    let s = src as *const u8;
    let mut i = 0;
    while i < n {
        ptr::write_volatile(d.add(i), ptr::read_volatile(s.add(i)));
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memmove(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    let d = dst as *mut u8;
    let s = src as *const u8;
    if (d as usize) <= (s as usize) {
        let mut i = 0;
        while i < n {
            ptr::write_volatile(d.add(i), ptr::read_volatile(s.add(i)));
            i += 1;
        }
    } else {
        let mut i = n;
        while i > 0 {
            i -= 1;
            ptr::write_volatile(d.add(i), ptr::read_volatile(s.add(i)));
        }
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut c_void, val: i32, n: usize) -> *mut c_void {
    let d = dst as *mut u8;
    let mut i = 0;
    while i < n {
        ptr::write_volatile(d.add(i), val as u8);
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    let pa = a as *const u8;
    let pb = b as *const u8;
    let mut i = 0;
    while i < n {
        let x = *pa.add(i);
        let y = *pb.add(i);
        if x != y {
            return (x as i32) - (y as i32);
        }
        i += 1;
    }
    0
}

// ============================================================================
// Win32 kernel32 imports via raw-dylib (zero Windows SDK .lib files required)
// ============================================================================
type Handle = *mut u8;
const INVALID_HANDLE_VALUE: Handle = usize::MAX as Handle;
const DLL_PROCESS_ATTACH: u32 = 1;
const PAGE_READWRITE: u32 = 0x04;
const PAGE_EXECUTE_READWRITE: u32 = 0x40;
const MEM_COMMIT: u32 = 0x1000;
const MEM_RESERVE: u32 = 0x2000;
const MEM_RELEASE: u32 = 0x8000;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_APPEND_DATA: u32 = 0x0004;
const FILE_SHARE_READ: u32 = 0x0000_0001;
const FILE_SHARE_WRITE: u32 = 0x0000_0002;
const OPEN_EXISTING: u32 = 3;
const OPEN_ALWAYS: u32 = 4;
const CREATE_ALWAYS: u32 = 2;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn DisableThreadLibraryCalls(hlib: Handle) -> i32;
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetModuleFileNameW(hmodule: Handle, buf: *mut u16, size: u32) -> u32;
    fn GetSystemDirectoryW(buf: *mut u16, size: u32) -> u32;
    fn LoadLibraryW(filename: *const u16) -> Handle;
    fn GetProcAddress(hmodule: Handle, proc_name: *const u8) -> usize;
    fn VirtualProtect(addr: *mut u8, size: usize, new_protect: u32, old_protect: *mut u32) -> i32;
    fn VirtualAlloc(addr: *mut u8, size: usize, alloc_type: u32, protect: u32) -> *mut u8;
    fn VirtualFree(addr: *mut u8, size: usize, free_type: u32) -> i32;
    fn FlushInstructionCache(hproc: Handle, base: *const u8, size: usize) -> i32;
    fn GetCurrentProcess() -> Handle;
    fn CreateFileW(
        filename: *const u16,
        access: u32,
        share: u32,
        security: *mut u8,
        disposition: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
    fn ReadFile(
        hfile: Handle,
        buf: *mut u8,
        to_read: u32,
        read_out: *mut u32,
        overlapped: *mut u8,
    ) -> i32;
    fn WriteFile(
        hfile: Handle,
        buf: *const u8,
        to_write: u32,
        written_out: *mut u32,
        overlapped: *mut u8,
    ) -> i32;
    fn CreateDirectoryW(path: *const u16, security: *mut u8) -> i32;
    fn CloseHandle(hobj: Handle) -> i32;
}

#[link(name = "ole32", kind = "raw-dylib")]
extern "system" {
    fn CoTaskMemAlloc(cb: usize) -> *mut u8;
    fn CoTaskMemFree(pv: *mut u8);
}

// ============================================================================
// version.dll 17-export dynamic proxy (loads real System32\version.dll lazily)
// ============================================================================
static VERSION_INIT_STATE: AtomicUsize = AtomicUsize::new(0);

#[no_mangle]
static mut ORIG_GetFileVersionInfoA: usize = 0;
#[no_mangle]
static mut ORIG_GetFileVersionInfoByHandle: usize = 0;
#[no_mangle]
static mut ORIG_GetFileVersionInfoExA: usize = 0;
#[no_mangle]
static mut ORIG_GetFileVersionInfoExW: usize = 0;
#[no_mangle]
static mut ORIG_GetFileVersionInfoSizeA: usize = 0;
#[no_mangle]
static mut ORIG_GetFileVersionInfoSizeExA: usize = 0;
#[no_mangle]
static mut ORIG_GetFileVersionInfoSizeExW: usize = 0;
#[no_mangle]
static mut ORIG_GetFileVersionInfoSizeW: usize = 0;
#[no_mangle]
static mut ORIG_GetFileVersionInfoW: usize = 0;
#[no_mangle]
static mut ORIG_VerFindFileA: usize = 0;
#[no_mangle]
static mut ORIG_VerFindFileW: usize = 0;
#[no_mangle]
static mut ORIG_VerInstallFileA: usize = 0;
#[no_mangle]
static mut ORIG_VerInstallFileW: usize = 0;
#[no_mangle]
static mut ORIG_VerLanguageNameA: usize = 0;
#[no_mangle]
static mut ORIG_VerLanguageNameW: usize = 0;
#[no_mangle]
static mut ORIG_VerQueryValueA: usize = 0;
#[no_mangle]
static mut ORIG_VerQueryValueW: usize = 0;

#[no_mangle]
pub unsafe extern "C" fn init_real_version_exports() {
    if VERSION_INIT_STATE.load(Ordering::Acquire) == 2 {
        return;
    }
    if VERSION_INIT_STATE
        .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        while VERSION_INIT_STATE.load(Ordering::Acquire) != 2 {
            core::hint::spin_loop();
        }
        return;
    }

    let mut path_buf = [0u16; 320];
    let len = GetSystemDirectoryW(path_buf.as_mut_ptr(), 280) as usize;
    if len > 0 && len < 280 {
        let suffix: [u16; 13] = [
            b'\\' as u16,
            b'v' as u16,
            b'e' as u16,
            b'r' as u16,
            b's' as u16,
            b'i' as u16,
            b'o' as u16,
            b'n' as u16,
            b'.' as u16,
            b'd' as u16,
            b'l' as u16,
            b'l' as u16,
            0,
        ];
        let mut i = 0;
        while i < suffix.len() {
            path_buf[len + i] = suffix[i];
            i += 1;
        }
        let hmod = LoadLibraryW(path_buf.as_ptr());
        if !hmod.is_null() {
            ORIG_GetFileVersionInfoA = GetProcAddress(hmod, b"GetFileVersionInfoA\0".as_ptr());
            ORIG_GetFileVersionInfoByHandle =
                GetProcAddress(hmod, b"GetFileVersionInfoByHandle\0".as_ptr());
            ORIG_GetFileVersionInfoExA = GetProcAddress(hmod, b"GetFileVersionInfoExA\0".as_ptr());
            ORIG_GetFileVersionInfoExW = GetProcAddress(hmod, b"GetFileVersionInfoExW\0".as_ptr());
            ORIG_GetFileVersionInfoSizeA =
                GetProcAddress(hmod, b"GetFileVersionInfoSizeA\0".as_ptr());
            ORIG_GetFileVersionInfoSizeExA =
                GetProcAddress(hmod, b"GetFileVersionInfoSizeExA\0".as_ptr());
            ORIG_GetFileVersionInfoSizeExW =
                GetProcAddress(hmod, b"GetFileVersionInfoSizeExW\0".as_ptr());
            ORIG_GetFileVersionInfoSizeW =
                GetProcAddress(hmod, b"GetFileVersionInfoSizeW\0".as_ptr());
            ORIG_GetFileVersionInfoW = GetProcAddress(hmod, b"GetFileVersionInfoW\0".as_ptr());
            ORIG_VerFindFileA = GetProcAddress(hmod, b"VerFindFileA\0".as_ptr());
            ORIG_VerFindFileW = GetProcAddress(hmod, b"VerFindFileW\0".as_ptr());
            ORIG_VerInstallFileA = GetProcAddress(hmod, b"VerInstallFileA\0".as_ptr());
            ORIG_VerInstallFileW = GetProcAddress(hmod, b"VerInstallFileW\0".as_ptr());
            ORIG_VerLanguageNameA = GetProcAddress(hmod, b"VerLanguageNameA\0".as_ptr());
            ORIG_VerLanguageNameW = GetProcAddress(hmod, b"VerLanguageNameW\0".as_ptr());
            ORIG_VerQueryValueA = GetProcAddress(hmod, b"VerQueryValueA\0".as_ptr());
            ORIG_VerQueryValueW = GetProcAddress(hmod, b"VerQueryValueW\0".as_ptr());
        }
    }

    VERSION_INIT_STATE.store(2, Ordering::Release);
}

macro_rules! define_proxy_stub {
    ($name:ident, $orig:ident) => {
        global_asm!(
            concat!(
                ".globl ", stringify!($name), "\n",
                stringify!($name), ":\n",
                "    mov rax, qword ptr [rip + ", stringify!($orig), "]\n",
                "    test rax, rax\n",
                "    jz 2f\n",
                "    jmp rax\n",
                "2:\n",
                "    push rcx\n",
                "    push rdx\n",
                "    push r8\n",
                "    push r9\n",
                "    sub rsp, 0x68\n",
                "    movaps xmmword ptr [rsp + 0x20], xmm0\n",
                "    movaps xmmword ptr [rsp + 0x30], xmm1\n",
                "    movaps xmmword ptr [rsp + 0x40], xmm2\n",
                "    movaps xmmword ptr [rsp + 0x50], xmm3\n",
                "    call init_real_version_exports\n",
                "    movaps xmm3, xmmword ptr [rsp + 0x50]\n",
                "    movaps xmm2, xmmword ptr [rsp + 0x40]\n",
                "    movaps xmm1, xmmword ptr [rsp + 0x30]\n",
                "    movaps xmm0, xmmword ptr [rsp + 0x20]\n",
                "    add rsp, 0x68\n",
                "    pop r9\n",
                "    pop r8\n",
                "    pop rdx\n",
                "    pop rcx\n",
                "    mov rax, qword ptr [rip + ", stringify!($orig), "]\n",
                "    test rax, rax\n",
                "    jz 3f\n",
                "    jmp rax\n",
                "3:\n",
                "    ret\n",
            )
        );
    };
}

define_proxy_stub!(proxy_GetFileVersionInfoA, ORIG_GetFileVersionInfoA);
define_proxy_stub!(proxy_GetFileVersionInfoByHandle, ORIG_GetFileVersionInfoByHandle);
define_proxy_stub!(proxy_GetFileVersionInfoExA, ORIG_GetFileVersionInfoExA);
define_proxy_stub!(proxy_GetFileVersionInfoExW, ORIG_GetFileVersionInfoExW);
define_proxy_stub!(proxy_GetFileVersionInfoSizeA, ORIG_GetFileVersionInfoSizeA);
define_proxy_stub!(proxy_GetFileVersionInfoSizeExA, ORIG_GetFileVersionInfoSizeExA);
define_proxy_stub!(proxy_GetFileVersionInfoSizeExW, ORIG_GetFileVersionInfoSizeExW);
define_proxy_stub!(proxy_GetFileVersionInfoSizeW, ORIG_GetFileVersionInfoSizeW);
define_proxy_stub!(proxy_GetFileVersionInfoW, ORIG_GetFileVersionInfoW);
define_proxy_stub!(proxy_VerFindFileA, ORIG_VerFindFileA);
define_proxy_stub!(proxy_VerFindFileW, ORIG_VerFindFileW);
define_proxy_stub!(proxy_VerInstallFileA, ORIG_VerInstallFileA);
define_proxy_stub!(proxy_VerInstallFileW, ORIG_VerInstallFileW);
define_proxy_stub!(proxy_VerLanguageNameA, ORIG_VerLanguageNameA);
define_proxy_stub!(proxy_VerLanguageNameW, ORIG_VerLanguageNameW);
define_proxy_stub!(proxy_VerQueryValueA, ORIG_VerQueryValueA);
define_proxy_stub!(proxy_VerQueryValueW, ORIG_VerQueryValueW);

// ============================================================================
// Configuration (loaded from SpellForceFix.ini next to SF3ClientFinal.exe)
// ============================================================================
struct Config {
    enabled: bool,
    enable_log: bool,
    // AI balance fixes
    disable_free_resources: bool,
    max_ai_economy_percent: u32,
    disable_siege_spam: bool,
    disable_double_production_buildings: bool,
    disable_spandau_aggression_cheats: bool,
    max_simultaneous_fronts: u32,
    disable_omniscience: bool,
    disable_infinite_stockpile: bool,
    // Stability & compatibility fixes
    fix_onedrive_documents: bool,
    custom_documents_dir: [u16; 260],
    custom_documents_dir_len: usize,
    fix_directinput_startup_freeze: bool,
    fix_xinput_controller_detection: bool,
    fix_proton_font_rendering: bool,
    // Reforced main campaign quest & cutscene trigger fixes
    fix_cutscene_skip_script_calls: bool,
    fix_campaign_scripts: bool,
}

impl Config {
    const fn default_balanced() -> Self {
        Self {
            enabled: true,
            enable_log: true,
            disable_free_resources: true,
            max_ai_economy_percent: 100,
            disable_siege_spam: true,
            disable_double_production_buildings: true,
            disable_spandau_aggression_cheats: true,
            max_simultaneous_fronts: 4,
            disable_omniscience: true,
            disable_infinite_stockpile: true,
            fix_onedrive_documents: true,
            custom_documents_dir: [0u16; 260],
            custom_documents_dir_len: 0,
            fix_directinput_startup_freeze: true,
            fix_xinput_controller_detection: true,
            fix_proton_font_rendering: true,
            fix_cutscene_skip_script_calls: true,
            fix_campaign_scripts: true,
        }
    }
}

fn ascii_lower(b: u8) -> u8 {
    if b >= b'A' && b <= b'Z' {
        b + 32
    } else {
        b
    }
}

fn trim_ascii(mut s: &[u8]) -> &[u8] {
    while let Some(&first) = s.first() {
        if first == b' ' || first == b'\t' || first == b'\r' || first == b'\n' {
            s = &s[1..];
        } else {
            break;
        }
    }
    while let Some(&last) = s.last() {
        if last == b' ' || last == b'\t' || last == b'\r' || last == b'\n' {
            s = &s[..s.len() - 1];
        } else {
            break;
        }
    }
    s
}

fn eq_ignore_ascii(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if ascii_lower(a[i]) != ascii_lower(b[i]) {
            return false;
        }
        i += 1;
    }
    true
}

fn parse_bool(v: &[u8]) -> Option<bool> {
    if eq_ignore_ascii(v, b"true") || eq_ignore_ascii(v, b"1") || eq_ignore_ascii(v, b"yes") {
        Some(true)
    } else if eq_ignore_ascii(v, b"false") || eq_ignore_ascii(v, b"0") || eq_ignore_ascii(v, b"no")
    {
        Some(false)
    } else {
        None
    }
}

fn parse_u32(v: &[u8]) -> Option<u32> {
    if v.is_empty() {
        return None;
    }
    let mut acc: u32 = 0;
    let mut i = 0;
    while i < v.len() {
        let c = v[i];
        if c < b'0' || c > b'9' {
            return None;
        }
        acc = acc.saturating_mul(10).saturating_add((c - b'0') as u32);
        i += 1;
    }
    Some(acc)
}

fn parse_ini(buf: &[u8], cfg: &mut Config) {
    let mut start = 0;
    while start < buf.len() {
        let mut end = start;
        while end < buf.len() && buf[end] != b'\n' {
            end += 1;
        }
        let mut line = trim_ascii(&buf[start..end]);
        start = if end < buf.len() { end + 1 } else { buf.len() };

        // Strip UTF-8 BOM on first line if present
        if line.len() >= 3 && line[0] == 0xEF && line[1] == 0xBB && line[2] == 0xBF {
            line = trim_ascii(&line[3..]);
        }
        if line.is_empty() || line[0] == b';' || line[0] == b'#' || line[0] == b'[' {
            continue;
        }

        // Find '='
        let mut eq_pos = None;
        let mut i = 0;
        while i < line.len() {
            if line[i] == b'=' {
                eq_pos = Some(i);
                break;
            }
            i += 1;
        }
        let eq = match eq_pos {
            Some(p) => p,
            None => continue,
        };

        let key = trim_ascii(&line[..eq]);
        // Strip inline comments from value
        let mut val_slice = &line[eq + 1..];
        let mut j = 0;
        while j < val_slice.len() {
            if val_slice[j] == b';' || val_slice[j] == b'#' {
                val_slice = &val_slice[..j];
                break;
            }
            j += 1;
        }
        let val = trim_ascii(val_slice);

        if eq_ignore_ascii(key, b"Enabled") {
            if let Some(b) = parse_bool(val) {
                cfg.enabled = b;
            }
        } else if eq_ignore_ascii(key, b"EnableLog") {
            if let Some(b) = parse_bool(val) {
                cfg.enable_log = b;
            }
        } else if eq_ignore_ascii(key, b"DisableFreeResources") {
            if let Some(b) = parse_bool(val) {
                cfg.disable_free_resources = b;
            }
        } else if eq_ignore_ascii(key, b"MaxAIEconomyPercent") {
            if let Some(n) = parse_u32(val) {
                cfg.max_ai_economy_percent = n;
            }
        } else if eq_ignore_ascii(key, b"DisableSiegeSpam") {
            if let Some(b) = parse_bool(val) {
                cfg.disable_siege_spam = b;
            }
        } else if eq_ignore_ascii(key, b"DisableDoubleProductionBuildings") {
            if let Some(b) = parse_bool(val) {
                cfg.disable_double_production_buildings = b;
            }
        } else if eq_ignore_ascii(key, b"DisableSpandauAggressionCheats") {
            if let Some(b) = parse_bool(val) {
                cfg.disable_spandau_aggression_cheats = b;
            }
        } else if eq_ignore_ascii(key, b"MaxSimultaneousFronts") {
            if let Some(n) = parse_u32(val) {
                cfg.max_simultaneous_fronts = n;
            }
        } else if eq_ignore_ascii(key, b"DisableOmniscience") {
            if let Some(b) = parse_bool(val) {
                cfg.disable_omniscience = b;
            }
        } else if eq_ignore_ascii(key, b"DisableInfiniteStockpile") {
            if let Some(b) = parse_bool(val) {
                cfg.disable_infinite_stockpile = b;
            }
        } else if eq_ignore_ascii(key, b"FixOneDriveDocuments") {
            if let Some(b) = parse_bool(val) {
                cfg.fix_onedrive_documents = b;
            }
        } else if eq_ignore_ascii(key, b"CustomDocumentsDir") {
            let mut k = 0;
            while k < val.len() && k < 259 {
                cfg.custom_documents_dir[k] = val[k] as u16;
                k += 1;
            }
            cfg.custom_documents_dir[k] = 0;
            cfg.custom_documents_dir_len = k;
        } else if eq_ignore_ascii(key, b"FixDirectInputStartupFreeze") {
            if let Some(b) = parse_bool(val) {
                cfg.fix_directinput_startup_freeze = b;
            }
        } else if eq_ignore_ascii(key, b"FixXInputControllerDetection") {
            if let Some(b) = parse_bool(val) {
                cfg.fix_xinput_controller_detection = b;
            }
        } else if eq_ignore_ascii(key, b"FixProtonFontRendering") {
            if let Some(b) = parse_bool(val) {
                cfg.fix_proton_font_rendering = b;
            }
        } else if eq_ignore_ascii(key, b"FixCutsceneSkipScriptCalls") {
            if let Some(b) = parse_bool(val) {
                cfg.fix_cutscene_skip_script_calls = b;
            }
        } else if eq_ignore_ascii(key, b"FixCampaignScripts") {
            if let Some(b) = parse_bool(val) {
                cfg.fix_campaign_scripts = b;
            }
        }
    }
}

// ============================================================================
// Lightweight file logger (pure kernel32, zero heap / zero CRT)
// ============================================================================
struct Logger {
    handle: Handle,
}

impl Logger {
    unsafe fn open(dir: &[u16], enabled: bool) -> Self {
        if !enabled {
            return Self {
                handle: INVALID_HANDLE_VALUE,
            };
        }
        let mut path = [0u16; 360];
        if !join_path(dir, b"SpellForceFix.log", &mut path) {
            return Self {
                handle: INVALID_HANDLE_VALUE,
            };
        }
        let h = CreateFileW(
            path.as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_READ,
            ptr::null_mut(),
            CREATE_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        );
        Self { handle: h }
    }

    unsafe fn write_bytes(&self, data: &[u8]) {
        if self.handle == INVALID_HANDLE_VALUE || self.handle.is_null() {
            return;
        }
        let mut written: u32 = 0;
        let _ = WriteFile(
            self.handle,
            data.as_ptr(),
            data.len() as u32,
            &mut written,
            ptr::null_mut(),
        );
    }

    unsafe fn write_line(&self, s: &str) {
        self.write_bytes(s.as_bytes());
        self.write_bytes(b"\r\n");
    }

    unsafe fn write_hex(&self, val: usize) {
        let mut buf = [0u8; 18];
        buf[0] = b'0';
        buf[1] = b'x';
        let digits = b"0123456789abcdef";
        let mut i = 0;
        while i < 16 {
            let shift = (15 - i) * 4;
            buf[2 + i] = digits[(val >> shift) & 0xf];
            i += 1;
        }
        self.write_bytes(&buf);
    }

    unsafe fn write_u32(&self, mut val: u32) {
        let mut buf = [0u8; 12];
        if val == 0 {
            self.write_bytes(b"0");
            return;
        }
        let mut idx = buf.len();
        while val > 0 && idx > 0 {
            idx -= 1;
            buf[idx] = b'0' + (val % 10) as u8;
            val /= 10;
        }
        self.write_bytes(&buf[idx..]);
    }

    unsafe fn close(self) {
        if self.handle != INVALID_HANDLE_VALUE && !self.handle.is_null() {
            let _ = CloseHandle(self.handle);
        }
    }
}

fn join_path(dir: &[u16], name_ascii: &[u8], out: &mut [u16]) -> bool {
    if dir.len() + name_ascii.len() + 1 > out.len() {
        return false;
    }
    let mut i = 0;
    while i < dir.len() {
        out[i] = dir[i];
        i += 1;
    }
    let mut j = 0;
    while j < name_ascii.len() {
        out[i + j] = name_ascii[j] as u16;
        j += 1;
    }
    out[i + j] = 0;
    true
}

// ============================================================================
// Verified byte patching helper
// ============================================================================
unsafe fn apply_patch(
    log: &Logger,
    base: usize,
    rva: usize,
    expected: &[u8],
    replacement: &[u8],
    name: &str,
) -> bool {
    if expected.len() != replacement.len() {
        return false;
    }
    let target = (base + rva) as *mut u8;
    let mut i = 0;
    while i < expected.len() {
        if ptr::read_volatile(target.add(i)) != expected[i] {
            log.write_bytes(b"[SKIP/MISMATCH] ");
            log.write_bytes(name.as_bytes());
            log.write_bytes(b" @ RVA ");
            log.write_hex(rva);
            log.write_bytes(b"\r\n");
            return false;
        }
        i += 1;
    }

    let mut old_prot: u32 = 0;
    if VirtualProtect(target, replacement.len(), PAGE_EXECUTE_READWRITE, &mut old_prot) == 0 {
        log.write_bytes(b"[ERR/VPROT] ");
        log.write_line(name);
        return false;
    }
    let mut k = 0;
    while k < replacement.len() {
        ptr::write_volatile(target.add(k), replacement[k]);
        k += 1;
    }
    let mut dummy: u32 = 0;
    let _ = VirtualProtect(target, replacement.len(), old_prot, &mut dummy);
    let _ = FlushInstructionCache(GetCurrentProcess(), target, replacement.len());

    log.write_bytes(b"[OK] ");
    log.write_bytes(name.as_bytes());
    log.write_bytes(b" @ RVA ");
    log.write_hex(rva);
    log.write_bytes(b"\r\n");
    true
}

// ============================================================================
// Runtime Detour: CLevelInstance::GetEconomySpeedMultiplier (RVA 0x179a940)
// Clamps effective AI economy speed multiplier to MaxAIEconomyPercent% of base
// while leaving human players and Easy AI (< cap) completely untouched.
// ============================================================================
static GAME_BASE: AtomicUsize = AtomicUsize::new(0);
static ECON_TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);
static MAX_AI_ECON_PCT: AtomicI64 = AtomicI64::new(100);

type FnGetEconomySpeed = unsafe extern "C" fn(*const u8, *mut i64, u8) -> *mut i64;
type FnGetFactionData = unsafe extern "C" fn(*const u8, u8) -> *const u8;
type FnGetAiList = unsafe extern "C" fn(*const u8) -> *const [usize; 2];
type FnGetAiBrain = unsafe extern "C" fn(*const u8) -> *const u8;
type FnGetAiDef = unsafe extern "C" fn(*const u8) -> *const u8;

unsafe extern "C" fn detour_get_economy_speed(
    level: *const u8,
    out_q20: *mut i64,
    faction: u8,
) -> *mut i64 {
    let tramp_addr = ECON_TRAMPOLINE.load(Ordering::Relaxed);
    let orig: FnGetEconomySpeed = core::mem::transmute(tramp_addr);
    let ret = orig(level, out_q20, faction);

    if level.is_null() || out_q20.is_null() {
        return ret;
    }

    let max_pct = MAX_AI_ECON_PCT.load(Ordering::Relaxed);
    if max_pct <= 0 {
        return ret;
    }

    let base = GAME_BASE.load(Ordering::Relaxed);
    let ai_mgr = *(level.add(0xea8) as *const *const u8);
    if ai_mgr.is_null() {
        return ret;
    }

    let get_ai_list: FnGetAiList = core::mem::transmute(base + 0x143fa30);
    let get_ai_brain: FnGetAiBrain = core::mem::transmute(base + 0x1451b50);
    let get_ai_def: FnGetAiDef = core::mem::transmute(base + 0x1447990);

    let vec_ptr = get_ai_list(ai_mgr);
    if vec_ptr.is_null() {
        return ret;
    }
    let mut cur = (*vec_ptr)[0] as *const *const u8;
    let end = (*vec_ptr)[1] as *const *const u8;

    let mut is_ai = false;
    while cur < end {
        let ai_faction = *cur;
        if !ai_faction.is_null() {
            let brain = get_ai_brain(ai_faction);
            if !brain.is_null() {
                let def = get_ai_def(brain);
                if !def.is_null() && *def.add(0x10) == faction {
                    is_ai = true;
                    break;
                }
            }
        }
        cur = cur.add(1);
    }

    if !is_ai {
        return ret;
    }

    let faction_mgr = *(level.add(0xe90) as *const *const u8);
    if faction_mgr.is_null() {
        return ret;
    }
    let get_faction_data: FnGetFactionData = core::mem::transmute(base + 0x1369190);
    let faction_data = get_faction_data(faction_mgr, faction);
    if faction_data.is_null() {
        return ret;
    }

    // Preserve global/base faction multiplier (e.g., Skirmish EconomySpeedMultiplier setting),
    // and cap AI bonus factor at max_pct%.
    let base_q20 = *(faction_data.add(0x100) as *const i64);
    if base_q20 > 0 {
        let cap_q20 = base_q20.saturating_mul(max_pct) / 100;
        let current = *out_q20;
        if current > cap_q20 {
            *out_q20 = cap_q20;
        }
    }

    ret
}

unsafe fn install_economy_detour(log: &Logger, base: usize, max_pct: u32) -> bool {
    const RVA: usize = 0x179a940;
    // Exact first 15 bytes of CLevelInstance_GetEconomySpeedMultiplier (zero RIP-relative ops):
    //   14179a940: 48 89 5c 24 08   MOV [RSP+0x08], RBX
    //   14179a945: 48 89 6c 24 18   MOV [RSP+0x18], RBP
    //   14179a94a: 48 89 74 24 20   MOV [RSP+0x20], RSI
    const EXPECTED: [u8; 15] = [
        0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0x6c, 0x24, 0x18, 0x48, 0x89, 0x74, 0x24, 0x20,
    ];

    let target = (base + RVA) as *mut u8;
    let mut i = 0;
    while i < EXPECTED.len() {
        if ptr::read_volatile(target.add(i)) != EXPECTED[i] {
            log.write_line("[SKIP/MISMATCH] CLevelInstance_GetEconomySpeedMultiplier detour");
            return false;
        }
        i += 1;
    }

    let tramp = VirtualAlloc(ptr::null_mut(), 64, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
    if tramp.is_null() {
        log.write_line("[ERR/VALLOC] Could not allocate economy detour trampoline");
        return false;
    }

    // Build trampoline: [15 original bytes] + FF 25 00 00 00 00 [u64 resume_addr]
    let mut k = 0;
    while k < 15 {
        ptr::write_volatile(tramp.add(k), EXPECTED[k]);
        k += 1;
    }
    let jmp_back: [u8; 6] = [0xFF, 0x25, 0x00, 0x00, 0x00, 0x00];
    k = 0;
    while k < 6 {
        ptr::write_volatile(tramp.add(15 + k), jmp_back[k]);
        k += 1;
    }
    let resume_addr = (base + RVA + 15) as u64;
    let resume_bytes = resume_addr.to_le_bytes();
    k = 0;
    while k < 8 {
        ptr::write_volatile(tramp.add(21 + k), resume_bytes[k]);
        k += 1;
    }
    let _ = FlushInstructionCache(GetCurrentProcess(), tramp, 32);

    GAME_BASE.store(base, Ordering::Relaxed);
    MAX_AI_ECON_PCT.store(max_pct as i64, Ordering::Relaxed);
    ECON_TRAMPOLINE.store(tramp as usize, Ordering::Release);

    // Build 15-byte absolute jump at RVA 0x179a940
    let mut patch = [0u8; 15];
    patch[0..6].copy_from_slice(&[0xFF, 0x25, 0x00, 0x00, 0x00, 0x00]);
    let detour_addr = (detour_get_economy_speed as *const () as usize as u64).to_le_bytes();
    patch[6..14].copy_from_slice(&detour_addr);
    patch[14] = 0x90;

    apply_patch(
        log,
        base,
        RVA,
        &EXPECTED,
        &patch,
        "MaxAIEconomyPercent detour (CLevelInstance_GetEconomySpeedMultiplier)",
    )
}

// ============================================================================
// Runtime IAT Hook: SHGetKnownFolderPath (RVA 0x1e309a0)
// Fixes startup NULL-deref crash in CSystem_GetDocumentsDir (0x141b79380) when
// FOLDERID_Documents fails, and redirects away from OneDrive-synced folders
// (or to CustomDocumentsDir if configured in SpellForceFix.ini).
// ============================================================================
type FnSHGetKnownFolderPath =
    unsafe extern "system" fn(*const u8, u32, Handle, *mut *mut u16) -> i32;

static ORIG_SH_GET_KNOWN_FOLDER_PATH: AtomicUsize = AtomicUsize::new(0);
static AVOID_ONEDRIVE: AtomicBool = AtomicBool::new(true);
static mut FALLBACK_DOCS_DIR: [u16; 360] = [0u16; 360];
static FALLBACK_DOCS_LEN: AtomicUsize = AtomicUsize::new(0);
static mut CUSTOM_DOCS_DIR: [u16; 260] = [0u16; 260];
static CUSTOM_DOCS_LEN: AtomicUsize = AtomicUsize::new(0);

fn contains_onedrive_w(ptr: *const u16) -> bool {
    if ptr.is_null() {
        return false;
    }
    const NEEDLE: [u8; 8] = *b"onedrive";
    let mut i = 0usize;
    unsafe {
        while i < 1024 {
            let c0 = *ptr.add(i);
            if c0 == 0 {
                return false;
            }
            if c0 <= 0x7F && ascii_lower(c0 as u8) == NEEDLE[0] {
                let mut matched = true;
                let mut j = 1usize;
                while j < NEEDLE.len() {
                    let cj = *ptr.add(i + j);
                    if cj == 0 || cj > 0x7F || ascii_lower(cj as u8) != NEEDLE[j] {
                        matched = false;
                        break;
                    }
                    j += 1;
                }
                if matched {
                    return true;
                }
            }
            i += 1;
        }
    }
    false
}

unsafe fn ensure_dir_exists_w(path: &[u16]) {
    let mut buf = [0u16; 360];
    let mut len = path.len();
    if len == 0 || len >= buf.len() {
        return;
    }
    while len > 0 && (path[len - 1] == b'\\' as u16 || path[len - 1] == b'/' as u16) {
        len -= 1;
    }
    if len == 0 {
        return;
    }
    let mut i = 0;
    while i < len {
        let ch = path[i];
        buf[i] = if ch == b'/' as u16 { b'\\' as u16 } else { ch };
        i += 1;
    }
    buf[len] = 0;

    // Create parent components iteratively (skip drive prefix like "C:\")
    let mut pos = if len >= 3 && buf[1] == b':' as u16 && buf[2] == b'\\' as u16 {
        3
    } else {
        0
    };
    while pos < len {
        if buf[pos] == b'\\' as u16 {
            buf[pos] = 0;
            let _ = CreateDirectoryW(buf.as_ptr(), ptr::null_mut());
            buf[pos] = b'\\' as u16;
        }
        pos += 1;
    }
    let _ = CreateDirectoryW(buf.as_ptr(), ptr::null_mut());
}

unsafe fn alloc_com_dir_w(src: &[u16]) -> *mut u16 {
    let mut len = src.len();
    while len > 0 && (src[len - 1] == b'\\' as u16 || src[len - 1] == b'/' as u16) {
        len -= 1;
    }
    if len == 0 {
        return ptr::null_mut();
    }
    ensure_dir_exists_w(&src[..len]);
    let mem = CoTaskMemAlloc((len + 1) * 2) as *mut u16;
    if mem.is_null() {
        return ptr::null_mut();
    }
    let mut i = 0;
    while i < len {
        ptr::write_volatile(mem.add(i), src[i]);
        i += 1;
    }
    ptr::write_volatile(mem.add(len), 0);
    mem
}

unsafe extern "system" fn detour_sh_get_known_folder_path(
    rfid: *const u8,
    flags: u32,
    token: Handle,
    out_path: *mut *mut u16,
) -> i32 {
    if out_path.is_null() {
        return 0x8007_0057u32 as i32; // E_INVALIDARG
    }
    *out_path = ptr::null_mut();

    // 1. Explicit CustomDocumentsDir override from SpellForceFix.ini
    let custom_len = CUSTOM_DOCS_LEN.load(Ordering::Relaxed);
    if custom_len > 0 {
        let custom_ptr = ptr::addr_of!(CUSTOM_DOCS_DIR) as *const u16;
        let custom_slice = core::slice::from_raw_parts(custom_ptr, custom_len);
        let allocated = alloc_com_dir_w(custom_slice);
        if !allocated.is_null() {
            *out_path = allocated;
            return 0; // S_OK
        }
    }

    // 2. Call real shell32!SHGetKnownFolderPath
    let orig_addr = ORIG_SH_GET_KNOWN_FOLDER_PATH.load(Ordering::Acquire);
    let hr = if orig_addr != 0 {
        let orig: FnSHGetKnownFolderPath = core::mem::transmute(orig_addr);
        orig(rfid, flags, token, out_path)
    } else {
        0x8000_4005u32 as i32 // E_FAIL
    };

    let failed = hr != 0 || (*out_path).is_null();
    let is_onedrive = !failed && AVOID_ONEDRIVE.load(Ordering::Relaxed) && contains_onedrive_w(*out_path);

    if failed || is_onedrive {
        if !(*out_path).is_null() {
            CoTaskMemFree(*out_path as *mut u8);
            *out_path = ptr::null_mut();
        }
        let fb_len = FALLBACK_DOCS_LEN.load(Ordering::Relaxed);
        if fb_len > 0 {
            let fb_ptr = ptr::addr_of!(FALLBACK_DOCS_DIR) as *const u16;
            let fb_slice = core::slice::from_raw_parts(fb_ptr, fb_len);
            let allocated = alloc_com_dir_w(fb_slice);
            if !allocated.is_null() {
                *out_path = allocated;
                return 0; // S_OK
            }
        }
    }

    hr
}

unsafe fn install_onedrive_documents_hook(
    log: &Logger,
    base: usize,
    dir_slice: &[u16],
    cfg: &Config,
) -> bool {
    // Verify call site at CSystem_GetDocumentsDir (0x141b793d9): CALL [0x141e309a0]
    const CALL_RVA: usize = 0x1b793d9;
    const EXPECTED_CALL: [u8; 6] = [0xff, 0x15, 0xc1, 0x75, 0x2b, 0x00];
    const IAT_RVA: usize = 0x1e309a0;

    let call_ptr = (base + CALL_RVA) as *const u8;
    let mut i = 0;
    while i < EXPECTED_CALL.len() {
        if ptr::read_volatile(call_ptr.add(i)) != EXPECTED_CALL[i] {
            log.write_line("[SKIP/MISMATCH] FixOneDriveDocuments (CSystem_GetDocumentsDir call site)");
            return false;
        }
        i += 1;
    }

    // Prepare fallback path: <GameDir>\UserData
    let fb_ptr = ptr::addr_of_mut!(FALLBACK_DOCS_DIR) as *mut u16;
    let fb_buf = core::slice::from_raw_parts_mut(fb_ptr, 360);
    if join_path(dir_slice, b"UserData", fb_buf) {
        FALLBACK_DOCS_LEN.store(dir_slice.len() + 8, Ordering::Relaxed);
    }

    // Store optional CustomDocumentsDir
    if cfg.custom_documents_dir_len > 0 {
        let custom_ptr = ptr::addr_of_mut!(CUSTOM_DOCS_DIR) as *mut u16;
        let mut k = 0;
        while k < cfg.custom_documents_dir_len {
            ptr::write_volatile(custom_ptr.add(k), cfg.custom_documents_dir[k]);
            k += 1;
        }
        ptr::write_volatile(custom_ptr.add(cfg.custom_documents_dir_len), 0);
        CUSTOM_DOCS_LEN.store(cfg.custom_documents_dir_len, Ordering::Relaxed);
    }
    AVOID_ONEDRIVE.store(cfg.fix_onedrive_documents, Ordering::Relaxed);

    let iat_slot = (base + IAT_RVA) as *mut usize;
    let orig = ptr::read_volatile(iat_slot);
    if orig == 0 {
        log.write_line("[ERR/IAT] SHGetKnownFolderPath IAT slot is null");
        return false;
    }
    ORIG_SH_GET_KNOWN_FOLDER_PATH.store(orig, Ordering::Release);

    let mut old_prot: u32 = 0;
    if VirtualProtect(iat_slot as *mut u8, 8, PAGE_READWRITE, &mut old_prot) == 0 {
        log.write_line("[ERR/VPROT] Could not unprotect SHGetKnownFolderPath IAT slot");
        return false;
    }
    ptr::write_volatile(iat_slot, detour_sh_get_known_folder_path as *const () as usize);
    let mut dummy: u32 = 0;
    let _ = VirtualProtect(iat_slot as *mut u8, 8, old_prot, &mut dummy);

    log.write_bytes(b"[OK] FixOneDriveDocuments IAT hook (SHGetKnownFolderPath) @ RVA ");
    log.write_hex(IAT_RVA);
    log.write_bytes(b"\r\n");
    true
}

// ============================================================================
// Runtime Detours: CCutScene::Stop (RVA 0x13c1e50) & CCutScene::End (RVA 0x13bcb60)
// Ensures every pending ScriptCall keyframe (event_time >= cur_time) is flushed
// once when a cutscene is skipped or finishes (fixes Prologue LC1_BaseCutscene
// attacker spawn softlock, The Eye gate/Rondar/Sentenza/Conclave cutscenes, etc.).
// ============================================================================
type FnCutSceneLifecycle = unsafe extern "C" fn(*mut u8, *const u8);
type FnCallLevelScriptMethod = unsafe extern "C" fn(*mut u8, *const u8);

static CUTSCENE_STOP_TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);
static CUTSCENE_END_TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);

unsafe fn flush_pending_cutscene_script_calls(cutscene: *mut u8, level: *const u8) {
    if cutscene.is_null() || level.is_null() {
        return;
    }
    let base = GAME_BASE.load(Ordering::Relaxed);
    if base == 0 {
        return;
    }
    let level_script = *(level.add(0x2c8) as *const *mut u8);
    if level_script.is_null() {
        return;
    }

    let ts_begin = *(cutscene.add(0x2d8) as *const *const *const u8);
    let ts_end = *(cutscene.add(0x2e0) as *const *const *const u8);
    let nm_begin = *(cutscene.add(0x288) as *const *const *const u8);
    let nm_end = *(cutscene.add(0x290) as *const *const *const u8);
    if ts_begin.is_null() || ts_end <= ts_begin || nm_begin.is_null() || nm_end <= nm_begin {
        return;
    }

    let ts_count = ((ts_end as usize) - (ts_begin as usize)) >> 3;
    let nm_count = ((nm_end as usize) - (nm_begin as usize)) >> 3;
    let count = if ts_count < nm_count { ts_count } else { nm_count };
    if count == 0 || count > 256 {
        return;
    }

    let cur_time_ptr = cutscene.add(0x340) as *mut i64;
    let cur_time = ptr::read_volatile(cur_time_ptr);
    if cur_time == i64::MAX {
        return;
    }
    // Mark all timeline events flushed so Stop + End cannot ever fire the same ScriptCall twice
    ptr::write_volatile(cur_time_ptr, i64::MAX);

    let call_method: FnCallLevelScriptMethod = core::mem::transmute(base + 0x1772310);
    let mut i = 0usize;
    while i < count {
        let ts_obj = *ts_begin.add(i);
        if !ts_obj.is_null() {
            let event_time = *(ts_obj.add(0x18) as *const i64);
            if event_time >= cur_time {
                let nm_obj = *nm_begin.add(i);
                if !nm_obj.is_null() {
                    call_method(level_script, nm_obj.add(0x18));
                }
            }
        }
        i += 1;
    }
}

unsafe extern "C" fn detour_cutscene_stop(cutscene: *mut u8, level: *const u8) {
    flush_pending_cutscene_script_calls(cutscene, level);
    let tramp_addr = CUTSCENE_STOP_TRAMPOLINE.load(Ordering::Acquire);
    if tramp_addr != 0 {
        let orig: FnCutSceneLifecycle = core::mem::transmute(tramp_addr);
        orig(cutscene, level);
    }
}

unsafe extern "C" fn detour_cutscene_end(cutscene: *mut u8, level: *const u8) {
    flush_pending_cutscene_script_calls(cutscene, level);
    let tramp_addr = CUTSCENE_END_TRAMPOLINE.load(Ordering::Acquire);
    if tramp_addr != 0 {
        let orig: FnCutSceneLifecycle = core::mem::transmute(tramp_addr);
        orig(cutscene, level);
    }
}

unsafe fn install_trampoline_detour(
    log: &Logger,
    base: usize,
    rva: usize,
    expected: &[u8],
    detour_fn: usize,
    tramp_slot: &AtomicUsize,
    name: &str,
) -> bool {
    let n = expected.len();
    if n < 14 || n > 24 {
        return false;
    }
    let target = (base + rva) as *mut u8;
    let mut i = 0;
    while i < n {
        if ptr::read_volatile(target.add(i)) != expected[i] {
            log.write_bytes(b"[SKIP/MISMATCH] ");
            log.write_bytes(name.as_bytes());
            log.write_bytes(b" @ RVA ");
            log.write_hex(rva);
            log.write_bytes(b"\r\n");
            return false;
        }
        i += 1;
    }

    let tramp = VirtualAlloc(ptr::null_mut(), 64, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
    if tramp.is_null() {
        log.write_bytes(b"[ERR/VALLOC] ");
        log.write_line(name);
        return false;
    }

    let mut k = 0;
    while k < n {
        ptr::write_volatile(tramp.add(k), expected[k]);
        k += 1;
    }
    let jmp_back: [u8; 6] = [0xFF, 0x25, 0x00, 0x00, 0x00, 0x00];
    k = 0;
    while k < 6 {
        ptr::write_volatile(tramp.add(n + k), jmp_back[k]);
        k += 1;
    }
    let resume_bytes = ((base + rva + n) as u64).to_le_bytes();
    k = 0;
    while k < 8 {
        ptr::write_volatile(tramp.add(n + 6 + k), resume_bytes[k]);
        k += 1;
    }
    let _ = FlushInstructionCache(GetCurrentProcess(), tramp, n + 14);
    tramp_slot.store(tramp as usize, Ordering::Release);

    let mut patch = [0x90u8; 24];
    patch[0..6].copy_from_slice(&[0xFF, 0x25, 0x00, 0x00, 0x00, 0x00]);
    patch[6..14].copy_from_slice(&(detour_fn as u64).to_le_bytes());

    apply_patch(log, base, rva, expected, &patch[..n], name)
}

unsafe fn install_cutscene_scriptcall_hooks(log: &Logger, base: usize) -> (bool, bool) {
    // CCutScene_Stop (0x1413c1e50) first 15 bytes:
    //   40 57                       PUSH RDI
    //   48 83 ec 40                 SUB RSP, 0x40
    //   48 c7 44 24 30 fe ff ff ff  MOV qword ptr [RSP + 0x30], -2
    const STOP_EXPECTED: [u8; 15] = [
        0x40, 0x57, 0x48, 0x83, 0xec, 0x40, 0x48, 0xc7, 0x44, 0x24, 0x30, 0xfe, 0xff, 0xff, 0xff,
    ];
    let ok1 = install_trampoline_detour(
        log,
        base,
        0x13c1e50,
        &STOP_EXPECTED,
        detour_cutscene_stop as *const () as usize,
        &CUTSCENE_STOP_TRAMPOLINE,
        "FixCutsceneSkipScriptCalls #1 (CCutScene_Stop)",
    );

    // CCutScene_End (0x1413bcb60) first 16 bytes:
    //   40 55 56 57 41 54 41 55 41 56 41 57  PUSH RBP..R15
    //   48 83 ec 30                          SUB RSP, 0x30
    const END_EXPECTED: [u8; 16] = [
        0x40, 0x55, 0x56, 0x57, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, 0x48, 0x83, 0xec,
        0x30,
    ];
    let ok2 = install_trampoline_detour(
        log,
        base,
        0x13bcb60,
        &END_EXPECTED,
        detour_cutscene_end as *const () as usize,
        &CUTSCENE_END_TRAMPOLINE,
        "FixCutsceneSkipScriptCalls #2 (CCutScene_End)",
    );

    (ok1, ok2)
}

// ============================================================================
// Runtime Detour: CScriptBuilder::AddSectionFromMemory (RVA 0x2f5320)
// Patches verified Reforced main campaign AngelScript bugs in memory right
// before compilation, without modifying any .pak files on disk.
// ============================================================================
#[repr(C)]
struct MsvcString {
    buf_or_ptr: [u8; 16],
    len: usize,
    cap: usize,
}

impl MsvcString {
    unsafe fn as_bytes(&self) -> &[u8] {
        let ptr = if self.cap >= 16 {
            *(self.buf_or_ptr.as_ptr() as *const *const u8)
        } else {
            self.buf_or_ptr.as_ptr()
        };
        if ptr.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(ptr, self.len)
        }
    }

    fn from_external(ptr: *const u8, len: usize) -> Self {
        let mut buf_or_ptr = [0u8; 16];
        buf_or_ptr[0..8].copy_from_slice(&(ptr as usize as u64).to_le_bytes());
        Self {
            buf_or_ptr,
            len,
            cap: if len >= 16 { len + 1 } else { 16 },
        }
    }
}

type FnAddScriptSection =
    unsafe extern "C" fn(*mut u8, *const MsvcString, *const MsvcString) -> u32;

static SCRIPT_BUILDER_TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);
static LOG_ENABLED_RUNTIME: AtomicBool = AtomicBool::new(false);
static mut LOG_FILE_PATH_W: [u16; 360] = [0u16; 360];
static LOG_FILE_PATH_LEN: AtomicUsize = AtomicUsize::new(0);

unsafe fn append_runtime_log(msg: &[u8]) {
    if !LOG_ENABLED_RUNTIME.load(Ordering::Relaxed) {
        return;
    }
    let len = LOG_FILE_PATH_LEN.load(Ordering::Relaxed);
    if len == 0 {
        return;
    }
    let path_ptr = ptr::addr_of!(LOG_FILE_PATH_W) as *const u16;
    let h = CreateFileW(
        path_ptr,
        FILE_APPEND_DATA,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        ptr::null_mut(),
        OPEN_ALWAYS,
        FILE_ATTRIBUTE_NORMAL,
        ptr::null_mut(),
    );
    if h != INVALID_HANDLE_VALUE && !h.is_null() {
        let mut written: u32 = 0;
        let _ = WriteFile(h, msg.as_ptr(), msg.len() as u32, &mut written, ptr::null_mut());
        let _ = CloseHandle(h);
    }
}

fn contains_ignore_ascii(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    let limit = haystack.len() - needle.len();
    let mut i = 0;
    while i <= limit {
        let mut ok = true;
        let mut j = 0;
        while j < needle.len() {
            if ascii_lower(haystack[i + j]) != ascii_lower(needle[j]) {
                ok = false;
                break;
            }
            j += 1;
        }
        if ok {
            return true;
        }
        i += 1;
    }
    false
}

fn find_bytes(haystack: &[u8], needle: &[u8], start: usize) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() || start > haystack.len() - needle.len() {
        return None;
    }
    let limit = haystack.len() - needle.len();
    let first = needle[0];
    let mut i = start;
    while i <= limit {
        if haystack[i] == first {
            let mut j = 1;
            let mut ok = true;
            while j < needle.len() {
                if haystack[i + j] != needle[j] {
                    ok = false;
                    break;
                }
                j += 1;
            }
            if ok {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

struct ScriptRule {
    find: &'static [u8],
    replace: &'static [u8],
}

// map_001: Prologue (LC1) & Loyalist Camp (LC3)
const MAP_001_RULES: &[ScriptRule] = &[
    // Fallback if LC1_BaseCutscene fails/skips before spawning LC1_CampAttackers
    ScriptRule {
        find: b"m_Reference.GetCreatureByName(\"LC1_Outpost_Guard_02\").SetImmortal(false);",
        replace: b"if(m_Reference.GetCreaturesFromSpawn(\"LC1_CampAttackers\").length() == 0 && m_Reference.GetJournal(0).GetTaskState(\"P1_Q1_Foothold\", \"P1_Q1_SetUpCamp\") == Unfinished){LC1_GuardsGatherCutsceneAttack();} m_Reference.GetCreatureByName(\"LC1_Outpost_Guard_02\").SetImmortal(false);",
    },
    // Fix operator precedence so faction 1 -> player 0 handover doesn't trigger LoseGame
    ScriptRule {
        find: b"if (_uPreviousOwnerFaction == 0 && _uNewOwnerFaction != 1 || _uPreviousOwnerFaction == 1)",
        replace: b"if ((_uPreviousOwnerFaction == 0 && _uNewOwnerFaction != 1) || (_uPreviousOwnerFaction == 1 && _uNewOwnerFaction != 0))",
    },
];

// map_009: Mulandir Defense (guard unchecked Spawn_*_BarrierMage[0] array accesses)
const MAP_009_RULES: &[ScriptRule] = &[
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\")[0].SetImmovable(false);",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\")[0].SetImmovable(false); }",
    },
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\")[0].SetDefensiveMode(false);",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\")[0].SetDefensiveMode(false); }",
    },
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\")[0].SetPOICategories(m_Reference, array<string> = {\"POI_NE_BarrierMage\"});",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\")[0].SetPOICategories(m_Reference, array<string> = {\"POI_NE_BarrierMage\"}); }",
    },
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\")[0].SetPOICategories(m_Reference, array<string> = {\"POI_AmbushDefense\"});",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\")[0].SetPOICategories(m_Reference, array<string> = {\"POI_AmbushDefense\"}); }",
    },
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\")[0].Stop(m_Reference);",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"Spawn_NE_BarrierMage\")[0].Stop(m_Reference); }",
    },
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"Spawn_SW_BarrierMage\")[0].SetImmovable(false);",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"Spawn_SW_BarrierMage\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"Spawn_SW_BarrierMage\")[0].SetImmovable(false); }",
    },
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"Spawn_SW_BarrierMage\")[0].SetDefensiveMode(false);",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"Spawn_SW_BarrierMage\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"Spawn_SW_BarrierMage\")[0].SetDefensiveMode(false); }",
    },
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"Spawn_SW_BarrierMage\")[0].SetPOICategories(m_Reference, array<string> = {\"POI_SW_BarrierMage\"});",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"Spawn_SW_BarrierMage\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"Spawn_SW_BarrierMage\")[0].SetPOICategories(m_Reference, array<string> = {\"POI_SW_BarrierMage\"}); }",
    },
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"Spawn_SW_BarrierMage\")[0].Stop(m_Reference);",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"Spawn_SW_BarrierMage\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"Spawn_SW_BarrierMage\")[0].Stop(m_Reference); }",
    },
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"Spawn_SE_BarrierMage\")[0].SetImmovable(false);",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"Spawn_SE_BarrierMage\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"Spawn_SE_BarrierMage\")[0].SetImmovable(false); }",
    },
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"Spawn_SE_BarrierMage\")[0].SetDefensiveMode(false);",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"Spawn_SE_BarrierMage\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"Spawn_SE_BarrierMage\")[0].SetDefensiveMode(false); }",
    },
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"Spawn_SE_BarrierMage\")[0].SetPOICategories(m_Reference, array<string> = {\"POI_SE_BarrierMage\"});",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"Spawn_SE_BarrierMage\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"Spawn_SE_BarrierMage\")[0].SetPOICategories(m_Reference, array<string> = {\"POI_SE_BarrierMage\"}); }",
    },
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"Spawn_SE_BarrierMage\")[0].Stop(m_Reference);",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"Spawn_SE_BarrierMage\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"Spawn_SE_BarrierMage\")[0].Stop(m_Reference); }",
    },
];

// map_016: Aonir's Blade (Return) — 4 verified quest/trigger bugs
const MAP_016_RULES: &[ScriptRule] = &[
    // Fix impossible enum comparison `GetTaskState(...) == Active && GetTaskState(...) == Unfinished`
    ScriptRule {
        find: b"else if(m_Reference.GetJournal(0).GetTaskState(\"P4_MAP016_StrengthenHumans\", \"P4_MAP016_FalconResources_ContactAgain\") == Active &&",
        replace: b"else if(m_Reference.GetJournal(0).IsTaskActive(\"P4_MAP016_StrengthenHumans\", \"P4_MAP016_FalconResources_ContactAgain\") == true &&",
    },
    // Fix wrong faction ID (1 -> 0) on AB2 intro cutscene finished listener
    ScriptRule {
        find: b"m_Reference.RegisterUIEvent(CutsceneFinished, TOnUIEvent(@this.OnCutsceneFinished_AB2_FinishedMapIntro), 1);",
        replace: b"m_Reference.RegisterUIEvent(CutsceneFinished, TOnUIEvent(@this.OnCutsceneFinished_AB2_FinishedMapIntro), 0);",
    },
    // Guard unchecked AB2_FalconSupplySoldier[0] before fortress gate unlock & Arenor dialogue
    ScriptRule {
        find: b"m_Reference.GetCreaturesFromSpawn(\"AB2_FalconSupplySoldier\")[0].Stop(m_Reference);",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"AB2_FalconSupplySoldier\").length() > 0) { m_Reference.GetCreaturesFromSpawn(\"AB2_FalconSupplySoldier\")[0].Stop(m_Reference); }",
    },
    // Fix GetDescriptionName() -> FindEntityName() on Sector_07 & Sector_06 Destroyed events
    ScriptRule {
        find: b"m_Reference.GetSectorByName(\"Sector_07\").GetBuildings()[i].GetDescriptionName());",
        replace: b"m_Reference.FindEntityName(m_Reference.GetSectorByName(\"Sector_07\").GetBuildings()[i]));",
    },
    ScriptRule {
        find: b"m_Reference.GetSectorByName(\"Sector_06\").GetBuildings()[i].GetDescriptionName());",
        replace: b"m_Reference.FindEntityName(m_Reference.GetSectorByName(\"Sector_06\").GetBuildings()[i]));",
    },
];

// map_021: The Eye (Overworld) — Godstone bidirectional link & VillageAbomination guard
const MAP_021_RULES: &[ScriptRule] = &[
    // Listen for GodstonePortalChanged on both Godstone_Castle and Godstone_Start
    ScriptRule {
        find: b"m_Reference.RegisterBuildingEventByIndividual(GodstonePortalChanged, TOnBuildingEvent(@this.OnGodstoneCastlePortalOpen), \"Godstone_Castle\");",
        replace: b"m_Reference.RegisterBuildingEventByIndividual(GodstonePortalChanged, TOnBuildingEvent(@this.OnGodstoneCastlePortalOpen), \"Godstone_Castle\"); m_Reference.RegisterBuildingEventByIndividual(GodstonePortalChanged, TOnBuildingEvent(@this.OnGodstoneCastlePortalOpen), \"Godstone_Start\");",
    },
    // Check bidirectional Godstone connection in OnTaskCompleted_ClearFortress
    ScriptRule {
        find: b"if(m_Reference.GetBuildingByName(\"Godstone_Castle\").GetConnectedGodstone() == m_Reference.GetBuildingByName(\"Godstone_Start\"))",
        replace: b"if(m_Reference.GetBuildingByName(\"Godstone_Castle\").GetConnectedGodstone() == m_Reference.GetBuildingByName(\"Godstone_Start\") || m_Reference.GetBuildingByName(\"Godstone_Start\").GetConnectedGodstone() == m_Reference.GetBuildingByName(\"Godstone_Castle\"))",
    },
    // Check bidirectional Godstone connection in OnGodstoneCastlePortalOpen
    ScriptRule {
        find: b"if( m_Reference.GetBuildingByName(\"Godstone_Castle\").GetConnectedGodstone() == m_Reference.GetBuildingByName(\"Godstone_Start\") )",
        replace: b"if( m_Reference.GetBuildingByName(\"Godstone_Castle\").GetConnectedGodstone() == m_Reference.GetBuildingByName(\"Godstone_Start\") || m_Reference.GetBuildingByName(\"Godstone_Start\").GetConnectedGodstone() == m_Reference.GetBuildingByName(\"Godstone_Castle\") )",
    },
    // Guard unchecked EY3_Spawn_VillageAbomination[0] in Visit 3 InitCommon_2
    ScriptRule {
        find: b"m_Reference.BeginNotification(0, \"QuestAvailable\", m_Reference.GetCreaturesFromSpawn(\"EY3_Spawn_VillageAbomination\")[0]);",
        replace: b"if (m_Reference.GetCreaturesFromSpawn(\"EY3_Spawn_VillageAbomination\").length() > 0) { m_Reference.BeginNotification(0, \"QuestAvailable\", m_Reference.GetCreaturesFromSpawn(\"EY3_Spawn_VillageAbomination\")[0]); }",
    },
];

// map_035: The Eye Dungeon (Isamo's Lab / Andra's Chamber) — prevent dual boss-end cutscene trigger
const MAP_035_RULES: &[ScriptRule] = &[
    ScriptRule {
        find: b"m_Reference.CancelTimer(TOnTimerEvent(@this.LacaineAttacksAvatar_Timer));",
        replace: b"m_Reference.UnregisterCreatureEvent(Damaged, TOnCreatureEvent(@this.OnDamaged_Lacaine)); m_Reference.UnregisterCreatureEvent(Damaged, TOnCreatureEvent(@this.OnDamaged_Avatar)); m_Reference.CancelTimer(TOnTimerEvent(@this.LacaineAttacksAvatar_Timer));",
    },
];

fn select_script_rules(section_name: &[u8]) -> Option<(&'static [u8], &'static [ScriptRule])> {
    if !contains_ignore_ascii(section_name, b"level.as") {
        return None;
    }
    if contains_ignore_ascii(section_name, b"map_001") {
        Some((b"[SCRIPT-OK] Patched map_001/scripts/level.as in memory\r\n", MAP_001_RULES))
    } else if contains_ignore_ascii(section_name, b"map_009") {
        Some((b"[SCRIPT-OK] Patched map_009/scripts/level.as in memory\r\n", MAP_009_RULES))
    } else if contains_ignore_ascii(section_name, b"map_016") {
        Some((b"[SCRIPT-OK] Patched map_016/scripts/level.as in memory\r\n", MAP_016_RULES))
    } else if contains_ignore_ascii(section_name, b"map_021") {
        Some((b"[SCRIPT-OK] Patched map_021/scripts/level.as in memory\r\n", MAP_021_RULES))
    } else if contains_ignore_ascii(section_name, b"map_035") {
        Some((b"[SCRIPT-OK] Patched map_035/scripts/level.as in memory\r\n", MAP_035_RULES))
    } else {
        None
    }
}

unsafe fn apply_script_rules(src: &[u8], rules: &[ScriptRule]) -> Option<(*mut u8, usize)> {
    // Quick check: does at least one rule match?
    let mut any_match = false;
    let mut r = 0;
    while r < rules.len() {
        if find_bytes(src, rules[r].find, 0).is_some() {
            any_match = true;
            break;
        }
        r += 1;
    }
    if !any_match {
        return None;
    }

    // Allocate two scratch buffers with generous headroom (src.len() + 16 KiB)
    let cap = src.len().saturating_add(16384);
    let mut cur_buf = VirtualAlloc(ptr::null_mut(), cap, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    let mut next_buf = VirtualAlloc(ptr::null_mut(), cap, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    if cur_buf.is_null() || next_buf.is_null() {
        if !cur_buf.is_null() {
            let _ = VirtualFree(cur_buf, 0, MEM_RELEASE);
        }
        if !next_buf.is_null() {
            let _ = VirtualFree(next_buf, 0, MEM_RELEASE);
        }
        return None;
    }

    ptr::copy_nonoverlapping(src.as_ptr(), cur_buf, src.len());
    let mut cur_len = src.len();

    r = 0;
    while r < rules.len() {
        let find = rules[r].find;
        let repl = rules[r].replace;
        let cur_slice = core::slice::from_raw_parts(cur_buf as *const u8, cur_len);
        if find_bytes(cur_slice, find, 0).is_some() {
            let mut out_len = 0usize;
            let mut pos = 0usize;
            let mut overflow = false;
            while pos < cur_len {
                if let Some(hit) = find_bytes(cur_slice, find, pos) {
                    let prefix_len = hit - pos;
                    if out_len + prefix_len + repl.len() + 1 > cap {
                        overflow = true;
                        break;
                    }
                    if prefix_len > 0 {
                        ptr::copy_nonoverlapping(cur_buf.add(pos), next_buf.add(out_len), prefix_len);
                        out_len += prefix_len;
                    }
                    if !repl.is_empty() {
                        ptr::copy_nonoverlapping(repl.as_ptr(), next_buf.add(out_len), repl.len());
                        out_len += repl.len();
                    }
                    pos = hit + find.len();
                } else {
                    let tail_len = cur_len - pos;
                    if out_len + tail_len + 1 > cap {
                        overflow = true;
                        break;
                    }
                    ptr::copy_nonoverlapping(cur_buf.add(pos), next_buf.add(out_len), tail_len);
                    out_len += tail_len;
                    break;
                }
            }
            if !overflow {
                let tmp = cur_buf;
                cur_buf = next_buf;
                next_buf = tmp;
                cur_len = out_len;
            }
        }
        r += 1;
    }

    *cur_buf.add(cur_len) = 0; // null-terminate C string
    let _ = VirtualFree(next_buf, 0, MEM_RELEASE);
    Some((cur_buf, cur_len))
}

unsafe extern "C" fn detour_add_script_section(
    builder: *mut u8,
    name: *const MsvcString,
    code: *const MsvcString,
) -> u32 {
    let tramp_addr = SCRIPT_BUILDER_TRAMPOLINE.load(Ordering::Acquire);
    let orig: FnAddScriptSection = core::mem::transmute(tramp_addr);

    if name.is_null() || code.is_null() {
        return orig(builder, name, code);
    }

    let name_bytes = (*name).as_bytes();
    if let Some((log_msg, rules)) = select_script_rules(name_bytes) {
        let code_bytes = (*code).as_bytes();
        if let Some((patched_ptr, patched_len)) = apply_script_rules(code_bytes, rules) {
            append_runtime_log(log_msg);
            let patched_str = MsvcString::from_external(patched_ptr, patched_len);
            let ret = orig(builder, name, &patched_str);
            let _ = VirtualFree(patched_ptr, 0, MEM_RELEASE);
            return ret;
        }
    }

    orig(builder, name, code)
}

unsafe fn install_campaign_script_hook(log: &Logger, base: usize) -> bool {
    // CScriptBuilder_AddSectionFromMemory (0x1402f5320) first 15 bytes:
    //   48 89 5c 24 08  MOV [RSP+0x08], RBX
    //   48 89 74 24 10  MOV [RSP+0x10], RSI
    //   57              PUSH RDI
    //   48 83 ec 30     SUB RSP, 0x30
    const EXPECTED: [u8; 15] = [
        0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0x74, 0x24, 0x10, 0x57, 0x48, 0x83, 0xec, 0x30,
    ];
    install_trampoline_detour(
        log,
        base,
        0x2f5320,
        &EXPECTED,
        detour_add_script_section as *const () as usize,
        &SCRIPT_BUILDER_TRAMPOLINE,
        "FixCampaignScripts detour (CScriptBuilder_AddSectionFromMemory)",
    )
}

// ============================================================================
// Process check & patch orchestration
// ============================================================================
fn ends_with_ignore_ascii_w(haystack: &[u16], needle_ascii: &[u8]) -> bool {
    if haystack.len() < needle_ascii.len() {
        return false;
    }
    let off = haystack.len() - needle_ascii.len();
    let mut i = 0;
    while i < needle_ascii.len() {
        let ch = haystack[off + i];
        if ch > 0x7F {
            return false;
        }
        if ascii_lower(ch as u8) != ascii_lower(needle_ascii[i]) {
            return false;
        }
        i += 1;
    }
    true
}

static mut INI_BUF: [u8; 4096] = [0u8; 4096];

#[inline(never)]
unsafe fn apply_all_patches() {
    let mut exe_path = [0u16; 320];
    let exe_len = GetModuleFileNameW(ptr::null_mut(), exe_path.as_mut_ptr(), 319) as usize;
    if exe_len == 0 || exe_len >= 319 {
        return;
    }
    let exe_slice = &exe_path[..exe_len];

    // Only patch SF3ClientFinal.exe (pass-through safely for DataEditor, LevelEditor, Launcher, etc.)
    if !ends_with_ignore_ascii_w(exe_slice, b"sf3clientfinal.exe") {
        return;
    }

    // Extract directory prefix including trailing '\'
    let mut dir_len = exe_len;
    while dir_len > 0 && exe_slice[dir_len - 1] != b'\\' as u16 && exe_slice[dir_len - 1] != b'/' as u16 {
        dir_len -= 1;
    }
    let dir_slice = &exe_slice[..dir_len];

    // Load SpellForceFix.ini if present
    let mut cfg = Config::default_balanced();
    let mut ini_loaded = false;
    let mut ini_path = [0u16; 360];
    if join_path(dir_slice, b"SpellForceFix.ini", &mut ini_path) {
        let h_ini = CreateFileW(
            ini_path.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ,
            ptr::null_mut(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        );
        if h_ini != INVALID_HANDLE_VALUE && !h_ini.is_null() {
            let mut bytes_read: u32 = 0;
            let ini_ptr = ptr::addr_of_mut!(INI_BUF) as *mut u8;
            if ReadFile(
                h_ini,
                ini_ptr,
                4096,
                &mut bytes_read,
                ptr::null_mut(),
            ) != 0
            {
                let ini_slice = core::slice::from_raw_parts(ini_ptr as *const u8, bytes_read as usize);
                parse_ini(ini_slice, &mut cfg);
                ini_loaded = true;
            }
            let _ = CloseHandle(h_ini);
        }
    }

    let log = Logger::open(dir_slice, cfg.enable_log);
    LOG_ENABLED_RUNTIME.store(cfg.enable_log, Ordering::Relaxed);
    {
        let lp = ptr::addr_of_mut!(LOG_FILE_PATH_W) as *mut u16;
        let lslice = core::slice::from_raw_parts_mut(lp, 360);
        if join_path(dir_slice, b"SpellForceFix.log", lslice) {
            LOG_FILE_PATH_LEN.store(dir_slice.len() + 17, Ordering::Relaxed);
        }
    }
    log.write_line("============================================================");
    log.write_line("SpellForceFix v1.0.0 (version.dll runtime proxy)");
    log.write_line(if ini_loaded {
        "Config: loaded SpellForceFix.ini"
    } else {
        "Config: SpellForceFix.ini not found, using balanced defaults"
    });

    let base = GetModuleHandleW(ptr::null()) as usize;
    GAME_BASE.store(base, Ordering::Relaxed);
    log.write_bytes(b"SF3ClientFinal.exe image base: ");
    log.write_hex(base);
    log.write_bytes(b"\r\n");

    if !cfg.enabled {
        log.write_line("Enabled = false in SpellForceFix.ini; no patches applied.");
        log.close();
        return;
    }

    let mut ok_count: u32 = 0;
    let mut fail_count: u32 = 0;
    macro_rules! track {
        ($expr:expr) => {
            if $expr {
                ok_count += 1;
            } else {
                fail_count += 1;
            }
        };
    }

    // 1. DisableFreeResources: skip free-resource HQ injection in CAIFaction_TickAndFreeResources
    if cfg.disable_free_resources {
        track!(apply_patch(
            &log,
            base,
            0x145115e,
            &[0x0f, 0x84, 0xc2, 0x09, 0x00, 0x00],
            &[0xe9, 0xc3, 0x09, 0x00, 0x00, 0x90],
            "DisableFreeResources (CAIFaction_TickAndFreeResources)",
        ));
    }

    // 2. MaxAIEconomyPercent: detour CLevelInstance_GetEconomySpeedMultiplier
    if cfg.max_ai_economy_percent > 0 {
        log.write_bytes(b"Setting MaxAIEconomyPercent = ");
        log.write_u32(cfg.max_ai_economy_percent);
        log.write_bytes(b"%\r\n");
        track!(install_economy_detour(&log, base, cfg.max_ai_economy_percent));
    }

    // 3. DisableSiegeSpam: remove Spandau 2x siege unit cap & 0.5x siege priority cost
    if cfg.disable_siege_spam {
        // CAITactics_EvaluateSiegeUnitCap: NOP out ADD R14D, R14D
        track!(apply_patch(
            &log,
            base,
            0x1596a5d,
            &[0x45, 0x03, 0xf6],
            &[0x90, 0x90, 0x90],
            "DisableSiegeSpam #1 - unit cap (CAITactics_EvaluateSiegeUnitCap)",
        ));
        // CAIProduction_SelectUnitsToTrain: skip halving priority penalty for siege/anti-building units
        track!(apply_patch(
            &log,
            base,
            0x15d13f2,
            &[0x0f, 0x84, 0xbe, 0x00, 0x00, 0x00],
            &[0xe9, 0xbf, 0x00, 0x00, 0x00, 0x90],
            "DisableSiegeSpam #2 - priority halving (CAIProduction_SelectUnitsToTrain)",
        ));
    }

    // 4. DisableDoubleProductionBuildings: remove Spandau 2x barracks/workshops per sector
    if cfg.disable_double_production_buildings {
        // CAIBuilder_CheckProductionBuildings: NOP out ADD ECX, ECX
        track!(apply_patch(
            &log,
            base,
            0x15da612,
            &[0x03, 0xc9],
            &[0x90, 0x90],
            "DisableDoubleProductionBuildings (CAIBuilder_CheckProductionBuildings)",
        ));
    }

    // 5. DisableSpandauAggressionCheats: remove unfair Difficulty==4 aggression/wave cheats
    if cfg.disable_spandau_aggression_cheats {
        // CAITactics_FormAttackWave #1: don't steal units from other squads
        track!(apply_patch(
            &log,
            base,
            0x159a874,
            &[0x75, 0x1e],
            &[0xeb, 0x1e],
            "DisableSpandauCheat #1 - squad unit stealing (CAITactics_FormAttackWave)",
        ));
        // CAITactics_FormAttackWave #2: commit max 50% of available army instead of 100%
        track!(apply_patch(
            &log,
            base,
            0x159aeca,
            &[0x75, 0x2d],
            &[0xeb, 0x2d],
            "DisableSpandauCheat #2 - 100% army commit (CAITactics_FormAttackWave)",
        ));
        // CAITactics_FormAttackWave #3: don't cut required attack force by 25% / force launch
        track!(apply_patch(
            &log,
            base,
            0x159b149,
            &[0x75, 0x61],
            &[0xeb, 0x61],
            "DisableSpandauCheat #3 - -25% attack threshold (CAITactics_FormAttackWave)",
        ));
        // CAISquad_EvaluateDefenseThreat: don't halve perceived strength of player defenses
        track!(apply_patch(
            &log,
            base,
            0x15b792b,
            &[0x75, 0x16],
            &[0xeb, 0x16],
            "DisableSpandauCheat #4 - defense threat halving (CAISquad_EvaluateDefenseThreat)",
        ));
        // CAITactics_UpdateAttackWaves: don't continuously merge reserve units into active attack squad
        track!(apply_patch(
            &log,
            base,
            0x15992d6,
            &[0x0f, 0x85, 0xbd, 0x00, 0x00, 0x00],
            &[0xe9, 0xbe, 0x00, 0x00, 0x00, 0x90],
            "DisableSpandauCheat #5 - continuous attack reinforcement (CAITactics_UpdateAttackWaves)",
        ));
        // CAISquad_UpdateRegroupAndChainAttack #1: keep normal regroup check
        track!(apply_patch(
            &log,
            base,
            0x15b6a09,
            &[0x0f, 0x84, 0xcc, 0x01, 0x00, 0x00],
            &[0x90, 0x90, 0x90, 0x90, 0x90, 0x90],
            "DisableSpandauCheat #6 - regroup skip 1 (CAISquad_UpdateRegroupAndChainAttack)",
        ));
        // CAISquad_UpdateRegroupAndChainAttack #2: don't immediately chain-attack adjacent sectors
        track!(apply_patch(
            &log,
            base,
            0x15b6f25,
            &[0x0f, 0x85, 0x30, 0x02, 0x00, 0x00],
            &[0xe9, 0x31, 0x02, 0x00, 0x00, 0x90],
            "DisableSpandauCheat #7 - chain-attack sectors (CAISquad_UpdateRegroupAndChainAttack)",
        ));
        // CAISquad_UpdateRegroupAndChainAttack #3: keep normal regroup check 2
        track!(apply_patch(
            &log,
            base,
            0x15b720a,
            &[0x75, 0x23],
            &[0xeb, 0x23],
            "DisableSpandauCheat #8 - regroup skip 2 (CAISquad_UpdateRegroupAndChainAttack)",
        ));
        // CAISquad_UpdateRegroupAndChainAttack #4: keep normal regroup check 3
        track!(apply_patch(
            &log,
            base,
            0x15b7255,
            &[0x0f, 0x84, 0x80, 0xf9, 0xff, 0xff],
            &[0x90, 0x90, 0x90, 0x90, 0x90, 0x90],
            "DisableSpandauCheat #9 - regroup skip 3 (CAISquad_UpdateRegroupAndChainAttack)",
        ));
        // CAIBuilder_UpdateConstructionQueue: skip extra Spandau rush-build passes
        track!(apply_patch(
            &log,
            base,
            0x15d6eb4,
            &[0x75, 0x43],
            &[0xeb, 0x43],
            "DisableSpandauCheat #10 - rush-build pass 1 (CAIBuilder_UpdateConstructionQueue)",
        ));
        track!(apply_patch(
            &log,
            base,
            0x15d7024,
            &[0x0f, 0x85, 0x8f, 0x00, 0x00, 0x00],
            &[0xe9, 0x90, 0x00, 0x00, 0x00, 0x90],
            "DisableSpandauCheat #11 - rush-build pass 2 (CAIBuilder_UpdateConstructionQueue)",
        ));
    }

    // 6. MaxSimultaneousFronts: cap total tactical squad slots (3 reserved + fronts)
    if cfg.max_simultaneous_fronts > 0 {
        let clamped = if cfg.max_simultaneous_fronts > 12 {
            12
        } else {
            cfg.max_simultaneous_fronts
        };
        let total_slots = 3u32 + clamped;
        let slot_bytes = total_slots.to_le_bytes();
        log.write_bytes(b"Setting MaxSimultaneousFronts = ");
        log.write_u32(clamped);
        log.write_bytes(b" (total squad slots = ");
        log.write_u32(total_slots);
        log.write_bytes(b")\r\n");

        // MOV ECX, 0x7 (Spandau path) -> MOV ECX, total_slots
        let mut pat_ecx = [0xb9, 0, 0, 0, 0];
        pat_ecx[1..5].copy_from_slice(&slot_bytes);
        track!(apply_patch(
            &log,
            base,
            0x1597456,
            &[0xb9, 0x07, 0x00, 0x00, 0x00],
            &pat_ecx,
            "MaxSimultaneousFronts #1 - Spandau slots (CAITactics_AllocateSquadSlot)",
        ));

        // MOV R8D, 0xf (Standard path) -> MOV R8D, total_slots
        let mut pat_r8d = [0x41, 0xb8, 0, 0, 0, 0];
        pat_r8d[2..6].copy_from_slice(&slot_bytes);
        track!(apply_patch(
            &log,
            base,
            0x159745b,
            &[0x41, 0xb8, 0x0f, 0x00, 0x00, 0x00],
            &pat_r8d,
            "MaxSimultaneousFronts #2 - standard slots (CAITactics_AllocateSquadSlot)",
        ));
    }

    // 7. DisableOmniscience: zero out per-tick Omniscience parameter in CAIAwareness_UpdateMapVision
    if cfg.disable_omniscience {
        // 141446600: MOV RDX, [RCX + 0x188] -> XOR EDX, EDX; NOP x5
        track!(apply_patch(
            &log,
            base,
            0x1446600,
            &[0x48, 0x8b, 0x91, 0x88, 0x01, 0x00, 0x00],
            &[0x31, 0xd2, 0x90, 0x90, 0x90, 0x90, 0x90],
            "DisableOmniscience (CAIAwareness_UpdateMapVision)",
        ));
    }

    // 8. DisableInfiniteStockpile: force CanStockpileInfiniteRes (flag 0x14) check to return false
    if cfg.disable_infinite_stockpile {
        // CAIEconomy_ManageWorkersAndStockpile: CALL CAIDefinition_HasFlag -> XOR EAX, EAX; NOP x3
        track!(apply_patch(
            &log,
            base,
            0x15a162a,
            &[0xe8, 0xf1, 0xba, 0xe9, 0xff],
            &[0x31, 0xc0, 0x90, 0x90, 0x90],
            "DisableInfiniteStockpile #1 (CAIEconomy_ManageWorkersAndStockpile)",
        ));
        track!(apply_patch(
            &log,
            base,
            0x15a169b,
            &[0xe8, 0x80, 0xba, 0xe9, 0xff],
            &[0x31, 0xc0, 0x90, 0x90, 0x90],
            "DisableInfiniteStockpile #2 (CAIEconomy_ManageWorkersAndStockpile)",
        ));
    }

    // 9. FixOneDriveDocuments: IAT hook on SHGetKnownFolderPath to prevent NULL-deref startup crash
    //    and redirect away from OneDrive-synced Documents folders (or to CustomDocumentsDir).
    if cfg.fix_onedrive_documents || cfg.custom_documents_dir_len > 0 {
        track!(install_onedrive_documents_hook(&log, base, dir_slice, &cfg));
    }

    // 10. FixDirectInputStartupFreeze: break infinite busy-loop on DIERR_INPUTLOST (0x8007001e)
    //     during mouse Acquire() in CInput_InitDirectInput.
    if cfg.fix_directinput_startup_freeze {
        track!(apply_patch(
            &log,
            base,
            0x1ba88a4,
            &[0x3d, 0x1e, 0x00, 0x07, 0x80, 0x75, 0x1c],
            &[0x3d, 0x1e, 0x00, 0x07, 0x80, 0xeb, 0x1c],
            "FixDirectInputStartupFreeze (CInput_InitDirectInput)",
        ));
    }

    // 11. FixXInputControllerDetection: check XINPUT_CAPABILITIES.Type (+0x20 == 1) instead of
    //     SubType (+0x21 == 1) so 3rd-party / DualSense / Steam Input / Proton pads are detected.
    if cfg.fix_xinput_controller_detection {
        track!(apply_patch(
            &log,
            base,
            0x1c0896b,
            &[0x80, 0x7c, 0x24, 0x21, 0x01],
            &[0x80, 0x7c, 0x24, 0x20, 0x01],
            "FixXInputControllerDetection (CInput_IsXInputGamepadConnected)",
        ));
    }

    // 12. FixProtonFontRendering: use D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE (2) instead of
    //     ClearType/Default (0) in CDspFontRendererDX11_Render to fix Wine/Proton font glitches.
    if cfg.fix_proton_font_rendering {
        track!(apply_patch(
            &log,
            base,
            0x1c265dd,
            &[0x33, 0xd2, 0xeb, 0x1c],
            &[0x90, 0x90, 0xeb, 0x17],
            "FixProtonFontRendering #1 - white text grayscale (CDspFontRendererDX11_Render)",
        ));
        track!(apply_patch(
            &log,
            base,
            0x1c265f8,
            &[0xba, 0x03, 0x00, 0x00, 0x00],
            &[0xba, 0x02, 0x00, 0x00, 0x00],
            "FixProtonFontRendering #2 - grayscale antialias mode (CDspFontRendererDX11_Render)",
        ));
    }

    // 13. FixCutsceneSkipScriptCalls: flush pending ScriptCall timeline events when a
    //     cutscene is skipped (CCutScene_Stop) or finishes at duration (CCutScene_End).
    if cfg.fix_cutscene_skip_script_calls {
        let (ok_stop, ok_end) = install_cutscene_scriptcall_hooks(&log, base);
        track!(ok_stop);
        track!(ok_end);
    }

    // 14. FixCampaignScripts: in-memory AngelScript fixes for verified Reforced main campaign
    //     softlocks/trigger bugs (map_001, map_009, map_016, map_021, map_035).
    if cfg.fix_campaign_scripts {
        track!(install_campaign_script_hook(&log, base));
    }

    log.write_bytes(b"Summary: ");
    log.write_u32(ok_count);
    log.write_bytes(b" applied, ");
    log.write_u32(fail_count);
    log.write_bytes(b" skipped/failed.\r\n");
    log.write_line("============================================================");
    log.close();
}

// ============================================================================
// DLL Entry Point
// ============================================================================
#[no_mangle]
pub unsafe extern "system" fn DllMain(hinst: Handle, reason: u32, _reserved: *mut u8) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        let _ = DisableThreadLibraryCalls(hinst);
        apply_all_patches();
    }
    1
}
