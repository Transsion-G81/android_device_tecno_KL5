#![allow(non_camel_case_types, non_snake_case, dead_code)]

use std::ffi::{c_char, c_int, c_uint, c_void};

pub const EFFECT_LIBRARY_TAG: u32 = 0x4145_4c54; // 'A','E','L','T' -> 54 4c 45 41 in LE memory
pub const EFFECT_LIBRARY_API_VERSION: u32 = 0x0003_0000;
pub const EFFECT_CONTROL_API_VERSION: u32 = 0x0002_0000;
pub const EFFECT_DESCRIPTOR_FLAGS: u32 = 0x0004_0001;

pub const EFFECT_CMD_INIT: u32 = 0;
pub const EFFECT_CMD_SET_CONFIG: u32 = 1;
pub const EFFECT_CMD_RESET: u32 = 2;
pub const EFFECT_CMD_ENABLE: u32 = 3;
pub const EFFECT_CMD_DISABLE: u32 = 4;
pub const EFFECT_CMD_SET_PARAM: u32 = 5;
pub const EFFECT_CMD_SET_PARAM_DEFERRED: u32 = 6;
pub const EFFECT_CMD_SET_PARAM_COMMIT: u32 = 7;
pub const EFFECT_CMD_GET_PARAM: u32 = 8;
pub const EFFECT_CMD_SET_DEVICE: u32 = 9;
pub const EFFECT_CMD_SET_VOLUME: u32 = 10;
pub const EFFECT_CMD_SET_AUDIO_MODE: u32 = 11;
pub const EFFECT_CMD_SET_CONFIG_REVERSE: u32 = 12;
pub const EFFECT_CMD_SET_INPUT_DEVICE: u32 = 13;
pub const EFFECT_CMD_DUMP: u32 = 0x15;

pub const AUDIO_FORMAT_PCM_16_BIT: u8 = 1;
pub const AUDIO_FORMAT_PCM_32_BIT: u8 = 3;
pub const AUDIO_FORMAT_PCM_FLOAT: u8 = 5;

pub const EINVAL: i32 = -22;
pub const ENOSYS: i32 = -38;
pub const ENOMEM: i32 = -12;
pub const ENOENT: i32 = -2;
pub const EPERM: i32 = -1;

// typeUuid: 1d4033c0-8557-11df-9f2d-0002a5d5c51b
pub const DTS_TYPE_UUID_LO: u64 = 0x11df_8557_1d40_33c0;
pub const DTS_TYPE_UUID_HI: u64 = 0x1bc5_d5a5_0200_9f2d;

// implUuid: 146edfc0-7ed2-11e4-80eb-0002a5d5c51b
pub const DTS_IMPL_UUID_LO: u64 = 0x11e4_7ed2_146e_dfc0;
pub const DTS_IMPL_UUID_HI: u64 = 0x1bc5_d5a5_0200_80eb;

#[repr(C)]
#[derive(Copy, Clone, Eq, PartialEq)]
pub struct EffectUuid {
    pub lo: u64,
    pub hi: u64,
}

pub const DTS_TYPE_UUID: EffectUuid = EffectUuid {
    lo: DTS_TYPE_UUID_LO,
    hi: DTS_TYPE_UUID_HI,
};

pub const DTS_IMPL_UUID: EffectUuid = EffectUuid {
    lo: DTS_IMPL_UUID_LO,
    hi: DTS_IMPL_UUID_HI,
};

#[repr(C)]
#[derive(Copy, Clone)]
pub struct EffectDescriptor {
    pub type_uuid: EffectUuid,
    pub uuid: EffectUuid,
    pub api_version: u32,
    pub flags: u32,
    pub cpu_load: u16,
    pub memory_usage: u16,
    pub name: [u8; 64],
    pub implementor: [u8; 64],
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct BufferProvider {
    pub get_buffer: *mut c_void,
    pub release_buffer: *mut c_void,
    pub cookie: *mut c_void,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct BufferConfig {
    pub buffer: AudioBuffer,
    pub sampling_rate: u32,
    pub channels: u32,
    pub buffer_provider: BufferProvider,
    pub format: u8,
    pub access_mode: u8,
    pub mask: u16,
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<BufferConfig>() == 0x38);
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<EffectConfig>() == 0x70);

#[repr(C)]
#[derive(Copy, Clone)]
pub struct EffectConfig {
    pub input_cfg: BufferConfig,
    pub output_cfg: BufferConfig,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub union AudioBufferRaw {
    pub raw: *mut c_void,
    pub f32_ptr: *mut f32,
    pub s32_ptr: *mut i32,
    pub s16_ptr: *mut i16,
    pub u8_ptr: *mut u8,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct AudioBuffer {
    pub frame_count: usize,
    pub data: AudioBufferRaw,
}

#[repr(C)]
pub struct EffectInterfaceS {
    pub process: Option<
        unsafe extern "C" fn(
            self_handle: *mut *const EffectInterfaceS,
            in_buf: *mut AudioBuffer,
            out_buf: *mut AudioBuffer,
        ) -> c_int,
    >,
    pub command: Option<
        unsafe extern "C" fn(
            self_handle: *mut *const EffectInterfaceS,
            cmd_code: u32,
            cmd_size: u32,
            p_cmd_data: *mut c_void,
            reply_size: *mut u32,
            p_reply_data: *mut c_void,
        ) -> c_int,
    >,
    pub get_descriptor: Option<
        unsafe extern "C" fn(
            self_handle: *mut *const EffectInterfaceS,
            p_descriptor: *mut EffectDescriptor,
        ) -> c_int,
    >,
    pub process_reverse: Option<
        unsafe extern "C" fn(
            self_handle: *mut *const EffectInterfaceS,
            in_buf: *mut AudioBuffer,
            out_buf: *mut AudioBuffer,
        ) -> c_int,
    >,
}

#[repr(C)]
pub struct AudioEffectLibrary {
    pub tag: u32,
    pub version: u32,
    pub name: *const c_char,
    pub implementor: *const c_char,
    pub create_effect: Option<
        unsafe extern "C" fn(
            uuid: *const EffectUuid,
            session_id: i32,
            io_id: i32,
            p_handle: *mut *mut *const EffectInterfaceS,
        ) -> c_int,
    >,
    pub release_effect:
        Option<unsafe extern "C" fn(handle: *mut *const EffectInterfaceS) -> c_int>,
    pub get_descriptor: Option<
        unsafe extern "C" fn(
            uuid: *const EffectUuid,
            p_descriptor: *mut EffectDescriptor,
        ) -> c_int,
    >,
}

unsafe impl Sync for AudioEffectLibrary {}
unsafe impl Sync for EffectInterfaceS {}

#[repr(C)]
pub struct EffectParam {
    pub status: i32,
    pub psize: u32,
    pub vsize: u32,
    pub data: [u8; 0],
}

#[repr(C)]
pub struct DtsPppApiInterface {
    pub pipeline: *mut c_void,
    pub get_sizeof: Option<unsafe extern "C" fn() -> usize>,
    pub create: Option<unsafe extern "C" fn(iface: *mut DtsPppApiInterface) -> c_int>,
    pub destroy: Option<unsafe extern "C" fn(pipeline: *mut c_void) -> c_int>,
    pub initialize: Option<unsafe extern "C" fn(pipeline: *mut c_void) -> c_int>,
    pub deinitialize: Option<unsafe extern "C" fn(pipeline: *mut c_void) -> c_int>,
    pub get_param:
        Option<unsafe extern "C" fn(pipeline: *mut c_void, id: u32, val: *mut c_void) -> c_int>,
    pub set_param:
        Option<unsafe extern "C" fn(pipeline: *mut c_void, id: u32, val: *const c_void) -> c_int>,
    pub process: Option<
        unsafe extern "C" fn(
            pipeline: *mut c_void,
            in_chans: *const *const f32,
            num_in_ch: c_uint,
            mode: c_uint,
            out_chans: *const *mut f32,
            out_type: c_uint,
            num_out_ch: c_uint,
            num_frames: c_uint,
        ) -> c_int,
    >,
}

pub const EAGLE_PARAM_SR_IN: u32 = 0x1001_5141;
pub const EAGLE_PARAM_CH_MASK_IN: u32 = 0x1001_5143;
pub const EAGLE_PARAM_CH_MASK_OUT: u32 = 0x1001_5146;
pub const EAGLE_PARAM_FLUSH_INTERNAL: u32 = 0x1001_5148;
pub const EAGLE_PARAM_FLUSH_CIRCULAR: u32 = 0x1001_5149;
pub const EAGLE_PARAM_DESCRIPTION: u32 = 0x1001_514d;
pub const EAGLE_PARAM_VERSION: u32 = 0x1001_514e;
pub const EAGLE_PARAM_CTRL_COEFFS_ALL: u32 = 0x1001_5217;

extern "C" {
    pub fn DTS_Eagle_API_InstallLicense(
        pipeline: *mut c_void,
        lic_path: *const c_char,
        flags: c_int,
        extra: c_int,
    ) -> c_int;
    pub fn DTS_EaglePipeline_API_GetSizeof() -> usize;
    pub fn DTS_EaglePipeline_API_Create(iface: *mut DtsPppApiInterface) -> c_int;
    pub fn DTS_EaglePipeline_API_Destroy(pipeline: *mut c_void) -> c_int;
    pub fn DTS_EaglePipeline_API_Initialize(pipeline: *mut c_void) -> c_int;
    pub fn DTS_EaglePipeline_API_Deinitialize(pipeline: *mut c_void) -> c_int;
    pub fn DTS_EaglePipeline_API_GetParam(
        pipeline: *mut c_void,
        id: u32,
        val: *mut c_void,
    ) -> c_int;
    pub fn DTS_EaglePipeline_API_SetParam(
        pipeline: *mut c_void,
        id: u32,
        val: *const c_void,
    ) -> c_int;
    pub fn DTS_EaglePipeline_API_Process(
        pipeline: *mut c_void,
        in_chans: *const *const f32,
        num_in_ch: c_uint,
        mode: c_uint,
        out_chans: *const *mut f32,
        out_type: c_uint,
        num_out_ch: c_uint,
        num_frames: c_uint,
    ) -> c_int;

    pub fn InitializeDTSLimiterF32(state: *mut u8) -> c_int;
    pub fn DTS_LimiterF32_InitConstants48k(state: *mut u8) -> c_int;
    pub fn DTS_LimiterF32_InitConstants96k(state: *mut u8) -> c_int;
    pub fn DTS_LimiterF32_InitConstants192k(state: *mut u8) -> c_int;
    pub fn DTSLimiterF32(
        chans: *const *mut f32,
        num_ch: c_uint,
        num_frames: c_uint,
        state: *mut u8,
    ) -> c_int;

    pub fn __android_log_print(prio: c_int, tag: *const c_char, fmt: *const c_char, ...) -> c_int;
}

pub fn log_info(msg: &str) {
    log_raw(4, msg);
}

pub fn log_warn(msg: &str) {
    log_raw(5, msg);
}

pub fn log_err(msg: &str) {
    log_raw(6, msg);
}

fn log_raw(prio: c_int, msg: &str) {
    let mut buf = [0u8; 512];
    let bytes = msg.as_bytes();
    let len = bytes.len().min(buf.len() - 1);
    buf[..len].copy_from_slice(&bytes[..len]);
    buf[len] = 0;
    unsafe {
        __android_log_print(
            prio,
            b"dtsaudio-rs\0".as_ptr() as *const c_char,
            b"%s\0".as_ptr() as *const c_char,
            buf.as_ptr() as *const c_char,
        );
    }
}
