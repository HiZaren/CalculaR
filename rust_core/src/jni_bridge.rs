//! Minimal zero-dependency JNI FFI bridge (`jni_sys`) and C-ABI exports for
//! `com.calcular.app.RustEngine`.
//!
//! Thread-safe handle table mapping opaque generational `jlong` IDs to
//! `Arc<NativeHandle>` so `nativeDestroy` is non-blocking and stale/double-destroyed
//! handles cannot cause use-after-free. In-flight evaluations/solves are cancelled
//! lock-free via a monotonic `AtomicU64` epoch counter.
//!
//! Vtable offsets match standard JNI 1.6 / Android NDK `jni.h`:
//!   167: NewStringUTF
//!   169: GetStringUTFChars
//!   170: ReleaseStringUTFChars
//!   228: ExceptionCheck

#![allow(non_camel_case_types, non_snake_case)]

use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::engine::CalculatorEngine;

pub type jint = i32;
pub type jlong = i64;
pub type jboolean = u8;
pub type jobject = *mut c_void;
pub type jstring = *mut c_void;
pub type JNIEnv = *const JNINativeInterface;

#[repr(C)]
pub struct JNINativeInterface {
    pub _pad0: [*const c_void; 167],
    pub NewStringUTF: unsafe extern "C" fn(env: *mut JNIEnv, utf: *const c_char) -> jstring,
    pub _pad1: *const c_void,
    pub GetStringUTFChars:
        unsafe extern "C" fn(env: *mut JNIEnv, s: jstring, is_copy: *mut jboolean) -> *const c_char,
    pub ReleaseStringUTFChars:
        unsafe extern "C" fn(env: *mut JNIEnv, s: jstring, chars: *const c_char),
    pub _pad2: [*const c_void; 57],
    pub ExceptionCheck: Option<unsafe extern "C" fn(env: *mut JNIEnv) -> jboolean>,
}

const _: () = {
    let p = std::mem::size_of::<*const c_void>();
    assert!(std::mem::offset_of!(JNINativeInterface, NewStringUTF) == 167 * p);
    assert!(std::mem::offset_of!(JNINativeInterface, GetStringUTFChars) == 169 * p);
    assert!(std::mem::offset_of!(JNINativeInterface, ReleaseStringUTFChars) == 170 * p);
    assert!(std::mem::offset_of!(JNINativeInterface, ExceptionCheck) == 228 * p);
};

struct NativeState {
    engine: CalculatorEngine,
    mutf8_scratch: Vec<u8>,
}

struct NativeHandle {
    state: Mutex<NativeState>,
    cancel_epoch: Arc<AtomicU64>,
}

struct HandleTable {
    next_id: i64,
    entries: HashMap<i64, Arc<NativeHandle>>,
}

impl HandleTable {
    fn new() -> Self {
        Self {
            next_id: 1,
            entries: HashMap::new(),
        }
    }

    fn insert(&mut self, handle: Arc<NativeHandle>) -> jlong {
        let mut id = self.next_id;
        if id <= 0 {
            id = 1;
        }
        while self.entries.contains_key(&id) {
            id = id.wrapping_add(1);
            if id <= 0 {
                id = 1;
            }
        }
        self.next_id = id.wrapping_add(1);
        if self.next_id <= 0 {
            self.next_id = 1;
        }
        self.entries.insert(id, handle);
        id
    }

    fn get(&self, id: jlong) -> Option<Arc<NativeHandle>> {
        if id <= 0 {
            return None;
        }
        self.entries.get(&id).cloned()
    }

    fn remove(&mut self, id: jlong) -> Option<Arc<NativeHandle>> {
        if id <= 0 {
            return None;
        }
        self.entries.remove(&id)
    }
}

fn handle_table() -> &'static Mutex<HandleTable> {
    static TABLE: OnceLock<Mutex<HandleTable>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(HandleTable::new()))
}

fn lookup_handle(id: jlong) -> Option<Arc<NativeHandle>> {
    if id <= 0 {
        return None;
    }
    handle_table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(id)
}

/// Encodes a Rust UTF-8 string into Android ART Modified UTF-8 bytes with a trailing NUL.
/// Fast-path bulk-copies bytes when there are no NUL bytes or 4-byte UTF-8 sequences.
pub(crate) fn encode_mutf8_into(s: &str, out: &mut Vec<u8>) {
    out.clear();
    let bytes = s.as_bytes();
    if !bytes.iter().any(|&b| b == 0 || b >= 0xF0) {
        out.reserve(bytes.len() + 1);
        out.extend_from_slice(bytes);
        out.push(0);
        return;
    }
    out.reserve(bytes.len() + 8);
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b != 0 && b < 0xF0 {
            i += 1;
            continue;
        }
        if i > start {
            out.extend_from_slice(&bytes[start..i]);
        }
        if b == 0 {
            out.push(0xC0);
            out.push(0x80);
            i += 1;
        } else {
            let ch = s[i..].chars().next().unwrap();
            let mut units = [0u16; 2];
            for &u in ch.encode_utf16(&mut units).iter() {
                out.push(0xE0 | ((u >> 12) as u8 & 0x0F));
                out.push(0x80 | ((u >> 6) as u8 & 0x3F));
                out.push(0x80 | (u as u8 & 0x3F));
            }
            i += ch.len_utf8();
        }
        start = i;
    }
    if start < bytes.len() {
        out.extend_from_slice(&bytes[start..]);
    }
    out.push(0);
}

/// Converts a Rust UTF-8 string into an Android ART Modified UTF-8 `CString`:
/// - `U+0000` becomes `0xC0 0x80`
/// - BMP chars (`U+0001..=U+FFFF`) pass through as standard UTF-8
/// - Supplementary chars (`>= U+10000`) encode as a 6-byte UTF-16 surrogate pair
pub fn rust_str_to_mutf8_cstring(s: &str) -> CString {
    let mut out = Vec::new();
    encode_mutf8_into(s, &mut out);
    // Safety: encode_mutf8_into encodes interior NULs as 0xC0 0x80 and appends a single trailing 0.
    CString::from_vec_with_nul(out).unwrap_or_default()
}

#[inline]
fn is_cont(b: u8) -> bool {
    (b & 0xC0) == 0x80
}

/// Decodes Android ART Modified UTF-8 bytes (without trailing NUL) into a Rust `String`.
/// Validates continuation bytes and emits U+FFFD for malformed sequences or unpaired surrogates.
pub fn mutf8_bytes_to_rust_string(bytes: &[u8]) -> String {
    // Fast path: pure valid UTF-8 with no 0xC0 0x80 or CESU-8 surrogates
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }

    let mut out = String::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i];
        if b0 < 0x80 {
            out.push(b0 as char);
            i += 1;
        } else if (b0 & 0xE0) == 0xC0 && i + 1 < bytes.len() && is_cont(bytes[i + 1]) {
            let b1 = bytes[i + 1];
            let cp = (((b0 & 0x1F) as u32) << 6) | ((b1 & 0x3F) as u32);
            if let Some(ch) = char::from_u32(cp) {
                out.push(ch);
            } else {
                out.push('\u{FFFD}');
            }
            i += 2;
        } else if (b0 & 0xF0) == 0xE0
            && i + 2 < bytes.len()
            && is_cont(bytes[i + 1])
            && is_cont(bytes[i + 2])
        {
            let b1 = bytes[i + 1];
            let b2 = bytes[i + 2];
            let u1 = (((b0 & 0x0F) as u32) << 12)
                | (((b1 & 0x3F) as u32) << 6)
                | ((b2 & 0x3F) as u32);
            // Check for surrogate pair (6-byte MUTF-8 sequence)
            if (0xD800..=0xDBFF).contains(&u1) {
                if i + 5 < bytes.len()
                    && (bytes[i + 3] & 0xF0) == 0xE0
                    && is_cont(bytes[i + 4])
                    && is_cont(bytes[i + 5])
                {
                    let u2 = (((bytes[i + 3] & 0x0F) as u32) << 12)
                        | (((bytes[i + 4] & 0x3F) as u32) << 6)
                        | ((bytes[i + 5] & 0x3F) as u32);
                    if (0xDC00..=0xDFFF).contains(&u2) {
                        let cp = 0x10000 + (((u1 - 0xD800) << 10) | (u2 - 0xDC00));
                        if let Some(ch) = char::from_u32(cp) {
                            out.push(ch);
                        } else {
                            out.push('\u{FFFD}');
                        }
                        i += 6;
                        continue;
                    }
                }
                // Unpaired high surrogate
                out.push('\u{FFFD}');
                i += 3;
                continue;
            }
            if (0xDC00..=0xDFFF).contains(&u1) {
                // Unpaired low surrogate
                out.push('\u{FFFD}');
                i += 3;
                continue;
            }
            if let Some(ch) = char::from_u32(u1) {
                out.push(ch);
            } else {
                out.push('\u{FFFD}');
            }
            i += 3;
        } else {
            out.push('\u{FFFD}');
            i += 1;
        }
    }
    out
}

unsafe fn jstring_to_string(env: *mut JNIEnv, js: jstring) -> Option<String> {
    if env.is_null() || (*env).is_null() || js.is_null() {
        return Some(String::new());
    }
    let vtable = &**env;
    let raw = (vtable.GetStringUTFChars)(env, js, ptr::null_mut());
    if raw.is_null() {
        // Pending OutOfMemoryError or JNI error: return None so caller aborts cleanly
        return None;
    }
    let bytes = CStr::from_ptr(raw).to_bytes();
    let result = mutf8_bytes_to_rust_string(bytes);
    (vtable.ReleaseStringUTFChars)(env, js, raw);
    if let Some(check_exc) = vtable.ExceptionCheck {
        if check_exc(env) != 0 {
            return None;
        }
    }
    Some(result)
}

unsafe fn string_to_jstring_with_scratch(
    env: *mut JNIEnv,
    s: &str,
    scratch: &mut Vec<u8>,
) -> jstring {
    if env.is_null() || (*env).is_null() {
        return ptr::null_mut();
    }
    let vtable = &**env;
    encode_mutf8_into(s, scratch);
    (vtable.NewStringUTF)(env, scratch.as_ptr() as *const c_char)
}

unsafe fn string_to_jstring(env: *mut JNIEnv, s: &str) -> jstring {
    if env.is_null() || (*env).is_null() {
        return ptr::null_mut();
    }
    let vtable = &**env;
    let cstr = rust_str_to_mutf8_cstring(s);
    (vtable.NewStringUTF)(env, cstr.as_ptr())
}

/// # Safety
/// Must be called via JNI with valid JNI environment pointers.
#[no_mangle]
pub unsafe extern "C" fn Java_com_calcular_app_RustEngine_nativeCreate(
    _env: *mut JNIEnv,
    _obj: jobject,
) -> jlong {
    let cancel_epoch = Arc::new(AtomicU64::new(0));
    let engine = CalculatorEngine::with_cancel_epoch(Arc::clone(&cancel_epoch));
    let handle = Arc::new(NativeHandle {
        state: Mutex::new(NativeState {
            engine,
            mutf8_scratch: Vec::with_capacity(1024),
        }),
        cancel_epoch,
    });
    handle_table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(handle)
}

/// Non-blocking destroy: cancels the handle's epoch and removes it from the handle table.
/// Any in-flight JNI call holding an `Arc<NativeHandle>` finishes safely without UAF.
///
/// # Safety
/// Must be called via JNI. Passing 0 or an already-destroyed ID is a safe no-op.
#[no_mangle]
pub unsafe extern "C" fn Java_com_calcular_app_RustEngine_nativeDestroy(
    _env: *mut JNIEnv,
    _obj: jobject,
    handle: jlong,
) {
    let removed = handle_table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(handle);
    if let Some(h) = removed {
        h.cancel_epoch.fetch_add(1, Ordering::Release);
    }
}

/// Signals immediate cancellation to any in-flight evaluation or equation/system solve
/// WITHOUT acquiring the engine mutex, returning the new monotonic cancel epoch.
///
/// # Safety
/// Must be called via JNI. Passing 0 or a stale ID safely returns 0.
#[no_mangle]
pub unsafe extern "C" fn Java_com_calcular_app_RustEngine_nativeCancel(
    _env: *mut JNIEnv,
    _obj: jobject,
    handle: jlong,
) -> jlong {
    let Some(h) = lookup_handle(handle) else {
        return 0;
    };
    (h.cancel_epoch.fetch_add(1, Ordering::Release).wrapping_add(1)) as jlong
}

/// # Safety
/// Must be called via JNI with valid `env`/`key_code`. `expected_epoch < 0` uses current epoch.
#[no_mangle]
pub unsafe extern "C" fn Java_com_calcular_app_RustEngine_nativeHandleKey(
    env: *mut JNIEnv,
    _obj: jobject,
    handle: jlong,
    key_code: jstring,
    expected_epoch: jlong,
) -> jstring {
    let Some(h) = lookup_handle(handle) else {
        return string_to_jstring(env, "");
    };
    let Some(key) = jstring_to_string(env, key_code) else {
        return ptr::null_mut();
    };
    let mut guard = h.state.lock().unwrap_or_else(|e| e.into_inner());
    let epoch = if expected_epoch < 0 {
        h.cancel_epoch.load(Ordering::Acquire)
    } else {
        expected_epoch as u64
    };
    guard.engine.set_active_cancel_epoch(epoch);
    let json = guard.engine.handle_key(&key);
    string_to_jstring_with_scratch(env, &json, &mut guard.mutf8_scratch)
}

/// # Safety
/// Must be called via JNI with valid `env`. `expected_epoch < 0` uses current epoch.
#[no_mangle]
pub unsafe extern "C" fn Java_com_calcular_app_RustEngine_nativeSetCursor(
    env: *mut JNIEnv,
    _obj: jobject,
    handle: jlong,
    slot_id: jint,
    offset: jint,
    expected_epoch: jlong,
) -> jstring {
    let Some(h) = lookup_handle(handle) else {
        return string_to_jstring(env, "");
    };
    let mut guard = h.state.lock().unwrap_or_else(|e| e.into_inner());
    let epoch = if expected_epoch < 0 {
        h.cancel_epoch.load(Ordering::Acquire)
    } else {
        expected_epoch as u64
    };
    guard.engine.set_active_cancel_epoch(epoch);
    let json = guard.engine.set_cursor(slot_id, offset);
    string_to_jstring_with_scratch(env, &json, &mut guard.mutf8_scratch)
}

/// # Safety
/// Must be called via JNI with valid `env`/`cmd_json`. `expected_epoch < 0` uses current epoch.
#[no_mangle]
pub unsafe extern "C" fn Java_com_calcular_app_RustEngine_nativeDispatchCommand(
    env: *mut JNIEnv,
    _obj: jobject,
    handle: jlong,
    cmd_json: jstring,
    expected_epoch: jlong,
) -> jstring {
    let Some(h) = lookup_handle(handle) else {
        return string_to_jstring(env, "");
    };
    let Some(cmd) = jstring_to_string(env, cmd_json) else {
        return ptr::null_mut();
    };
    let mut guard = h.state.lock().unwrap_or_else(|e| e.into_inner());
    let epoch = if expected_epoch < 0 {
        h.cancel_epoch.load(Ordering::Acquire)
    } else {
        expected_epoch as u64
    };
    guard.engine.set_active_cancel_epoch(epoch);
    let json = guard.engine.dispatch_command(&cmd);
    string_to_jstring_with_scratch(env, &json, &mut guard.mutf8_scratch)
}
