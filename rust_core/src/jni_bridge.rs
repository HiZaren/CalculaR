//! Minimal zero-dependency JNI FFI bridge (`jni_sys`) and C-ABI exports for
//! `com.calcular.app.RustEngine`.
//!
//! Thread-safe handle wrapping `CalculatorEngine` in a `Mutex` alongside a lock-free
//! `Arc<AtomicBool>` cancellation flag so in-flight evaluations/solves can be
//! cancelled immediately from another thread without blocking on the engine lock.
//!
//! Vtable offsets match standard JNI 1.6 / Android NDK `jni.h`:
//!   167: NewStringUTF
//!   169: GetStringUTFChars
//!   170: ReleaseStringUTFChars

#![allow(non_camel_case_types, non_snake_case)]

use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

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
}

struct NativeHandle {
    engine: Mutex<CalculatorEngine>,
    cancel: Arc<AtomicBool>,
}

/// Converts a Rust UTF-8 string into an Android ART Modified UTF-8 `CString`:
/// - `U+0000` becomes `0xC0 0x80`
/// - BMP chars (`U+0001..=U+FFFF`) pass through as standard UTF-8
/// - Supplementary chars (`>= U+10000`) encode as a 6-byte UTF-16 surrogate pair
pub fn rust_str_to_mutf8_cstring(s: &str) -> CString {
    let mut out = Vec::with_capacity(s.len() + 1);
    for ch in s.chars() {
        let cp = ch as u32;
        if cp == 0 {
            out.push(0xC0);
            out.push(0x80);
        } else if cp <= 0xFFFF {
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        } else {
            let mut units = [0u16; 2];
            let encoded = ch.encode_utf16(&mut units);
            for &u in encoded.iter() {
                out.push(0xE0 | ((u >> 12) as u8 & 0x0F));
                out.push(0x80 | ((u >> 6) as u8 & 0x3F));
                out.push(0x80 | (u as u8 & 0x3F));
            }
        }
    }
    // Safety: out contains no interior NUL bytes because U+0000 was encoded as 0xC0 0x80.
    CString::new(out).unwrap_or_default()
}

/// Decodes Android ART Modified UTF-8 bytes (without trailing NUL) into a Rust `String`.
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
        } else if (b0 & 0xE0) == 0xC0 && i + 1 < bytes.len() {
            let b1 = bytes[i + 1];
            let cp = (((b0 & 0x1F) as u32) << 6) | ((b1 & 0x3F) as u32);
            if let Some(ch) = char::from_u32(cp) {
                out.push(ch);
            }
            i += 2;
        } else if (b0 & 0xF0) == 0xE0 && i + 2 < bytes.len() {
            let b1 = bytes[i + 1];
            let b2 = bytes[i + 2];
            let u1 = (((b0 & 0x0F) as u32) << 12)
                | (((b1 & 0x3F) as u32) << 6)
                | ((b2 & 0x3F) as u32);
            // Check for surrogate pair (6-byte MUTF-8 sequence)
            if (0xD800..=0xDBFF).contains(&u1) && i + 5 < bytes.len() && (bytes[i + 3] & 0xF0) == 0xE0
            {
                let u2 = (((bytes[i + 3] & 0x0F) as u32) << 12)
                    | (((bytes[i + 4] & 0x3F) as u32) << 6)
                    | ((bytes[i + 5] & 0x3F) as u32);
                if (0xDC00..=0xDFFF).contains(&u2) {
                    let cp = 0x10000 + (((u1 - 0xD800) << 10) | (u2 - 0xDC00));
                    if let Some(ch) = char::from_u32(cp) {
                        out.push(ch);
                    }
                    i += 6;
                    continue;
                }
            }
            if let Some(ch) = char::from_u32(u1) {
                out.push(ch);
            }
            i += 3;
        } else {
            out.push('\u{FFFD}');
            i += 1;
        }
    }
    out
}

unsafe fn jstring_to_string(env: *mut JNIEnv, js: jstring) -> String {
    if env.is_null() || (*env).is_null() || js.is_null() {
        return String::new();
    }
    let vtable = &**env;
    let raw = (vtable.GetStringUTFChars)(env, js, ptr::null_mut());
    if raw.is_null() {
        return String::new();
    }
    let bytes = CStr::from_ptr(raw).to_bytes();
    let result = mutf8_bytes_to_rust_string(bytes);
    (vtable.ReleaseStringUTFChars)(env, js, raw);
    result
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
    _class: jobject,
) -> jlong {
    let cancel = Arc::new(AtomicBool::new(false));
    let engine = CalculatorEngine::with_cancel_flag(Arc::clone(&cancel));
    let handle = Box::new(NativeHandle {
        engine: Mutex::new(engine),
        cancel,
    });
    Box::into_raw(handle) as usize as jlong
}

/// # Safety
/// `handle` must be a valid pointer returned by `nativeCreate` (or 0) and not previously destroyed.
#[no_mangle]
pub unsafe extern "C" fn Java_com_calcular_app_RustEngine_nativeDestroy(
    _env: *mut JNIEnv,
    _class: jobject,
    handle: jlong,
) {
    if handle != 0 {
        let ptr = (handle as usize) as *mut NativeHandle;
        (*ptr).cancel.store(true, Ordering::Relaxed);
        drop(Box::from_raw(ptr));
    }
}

/// Signals immediate cancellation to any in-flight evaluation or equation/system solve
/// WITHOUT acquiring the engine mutex.
///
/// # Safety
/// `handle` must be a live handle returned by `nativeCreate` (or 0).
#[no_mangle]
pub unsafe extern "C" fn Java_com_calcular_app_RustEngine_nativeCancel(
    _env: *mut JNIEnv,
    _class: jobject,
    handle: jlong,
) {
    if handle != 0 {
        let h = &*((handle as usize) as *const NativeHandle);
        h.cancel.store(true, Ordering::Relaxed);
    }
}

/// # Safety
/// Must be called via JNI with a live `handle` (or 0) and valid `env`/`key_code`.
#[no_mangle]
pub unsafe extern "C" fn Java_com_calcular_app_RustEngine_nativeHandleKey(
    env: *mut JNIEnv,
    _class: jobject,
    handle: jlong,
    key_code: jstring,
) -> jstring {
    if handle == 0 {
        return string_to_jstring(env, "");
    }
    let h = &*((handle as usize) as *const NativeHandle);
    let key = jstring_to_string(env, key_code);
    let mut engine = h.engine.lock().unwrap_or_else(|e| e.into_inner());
    h.cancel.store(false, Ordering::Relaxed);
    let json = engine.handle_key(&key);
    string_to_jstring(env, &json)
}

/// # Safety
/// Must be called via JNI with a live `handle` (or 0) and valid `env`.
#[no_mangle]
pub unsafe extern "C" fn Java_com_calcular_app_RustEngine_nativeSetCursor(
    env: *mut JNIEnv,
    _class: jobject,
    handle: jlong,
    slot_id: jint,
    offset: jint,
) -> jstring {
    if handle == 0 {
        return string_to_jstring(env, "");
    }
    let h = &*((handle as usize) as *const NativeHandle);
    let mut engine = h.engine.lock().unwrap_or_else(|e| e.into_inner());
    h.cancel.store(false, Ordering::Relaxed);
    let json = engine.set_cursor(slot_id, offset);
    string_to_jstring(env, &json)
}

/// # Safety
/// Must be called via JNI with a live `handle` (or 0) and valid `env`/`cmd_json`.
#[no_mangle]
pub unsafe extern "C" fn Java_com_calcular_app_RustEngine_nativeDispatchCommand(
    env: *mut JNIEnv,
    _class: jobject,
    handle: jlong,
    cmd_json: jstring,
) -> jstring {
    if handle == 0 {
        return string_to_jstring(env, "");
    }
    let h = &*((handle as usize) as *const NativeHandle);
    let cmd = jstring_to_string(env, cmd_json);
    let mut engine = h.engine.lock().unwrap_or_else(|e| e.into_inner());
    h.cancel.store(false, Ordering::Relaxed);
    let json = engine.dispatch_command(&cmd);
    string_to_jstring(env, &json)
}
