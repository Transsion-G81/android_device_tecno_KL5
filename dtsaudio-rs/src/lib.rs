#![allow(non_snake_case)]
#![allow(clippy::all)]
#![allow(clippy::undocumented_unsafe_blocks)]

mod cache;
mod effect;
mod ffi;
mod params;

use std::ffi::{c_char, c_int};

use crate::effect::{create_effect_instance, fill_descriptor, release_effect_instance};
use crate::ffi::{
    AudioEffectLibrary, EffectDescriptor, EffectInterfaceS, EffectUuid, DTS_IMPL_UUID,
    EFFECT_LIBRARY_API_VERSION, EFFECT_LIBRARY_TAG, EINVAL, ENOENT,
};

static LIB_NAME: &[u8] = b"DTS Audio Library\0";
static LIB_IMPL: &[u8] = b"Xperi Corp (Rust)\0";

unsafe extern "C" fn lib_create_effect(
    uuid: *const EffectUuid,
    session_id: i32,
    io_id: i32,
    p_handle: *mut *mut *const EffectInterfaceS,
) -> c_int {
    create_effect_instance(uuid, session_id, io_id, p_handle)
}

unsafe extern "C" fn lib_release_effect(handle: *mut *const EffectInterfaceS) -> c_int {
    release_effect_instance(handle)
}

unsafe extern "C" fn lib_get_descriptor(
    uuid: *const EffectUuid,
    p_descriptor: *mut EffectDescriptor,
) -> c_int {
    if uuid.is_null() || p_descriptor.is_null() {
        return EINVAL;
    }
    if *uuid != DTS_IMPL_UUID {
        return ENOENT;
    }
    fill_descriptor(&mut *p_descriptor);
    0
}

#[no_mangle]
pub static AUDIO_EFFECT_LIBRARY_INFO_SYM: AudioEffectLibrary = AudioEffectLibrary {
    tag: EFFECT_LIBRARY_TAG,
    version: EFFECT_LIBRARY_API_VERSION,
    name: LIB_NAME.as_ptr() as *const c_char,
    implementor: LIB_IMPL.as_ptr() as *const c_char,
    create_effect: Some(lib_create_effect),
    release_effect: Some(lib_release_effect),
    get_descriptor: Some(lib_get_descriptor),
};

#[no_mangle]
pub static AELI: AudioEffectLibrary = AudioEffectLibrary {
    tag: EFFECT_LIBRARY_TAG,
    version: EFFECT_LIBRARY_API_VERSION,
    name: LIB_NAME.as_ptr() as *const c_char,
    implementor: LIB_IMPL.as_ptr() as *const c_char,
    create_effect: Some(lib_create_effect),
    release_effect: Some(lib_release_effect),
    get_descriptor: Some(lib_get_descriptor),
};
