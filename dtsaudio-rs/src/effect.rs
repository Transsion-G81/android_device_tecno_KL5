#![allow(non_snake_case, dead_code)]

use std::ffi::{c_char, c_int, c_void, CStr};
use std::io::Write;
use std::os::fd::FromRawFd;
use std::ptr;
use std::slice;

use crate::cache::{with_global_state, CTRL_COEFFS_OFFSET};
use crate::ffi::*;
use crate::params::{handle_get_param, handle_set_param};

const MAX_CHUNK_FRAMES: usize = 1024;
const STATE_UNINIT: i32 = 0;
const STATE_INITIALIZED: i32 = 1;
const STATE_ENABLED: i32 = 2;

#[repr(C, align(16))]
pub struct AlignedLimiter([u8; 4096]);

#[repr(C)]
pub struct DtsHandle {
    pub vtable: *const EffectInterfaceS,
    pub obj: *mut DtsObject,
}

#[repr(C)]
pub struct DtsObject {
    pub state: i32,
    pub session_id: i32,
    pub io_id: i32,
    pub sampling_rate: u32,
    pub in_ch_mask: u32,
    pub out_ch_mask: u32,
    pub in_ch_count: usize,
    pub in_format: u8,
    pub out_format: u8,
    pub pipeline: *mut c_void,
    pub iface: DtsPppApiInterface,
    pub limiter: AlignedLimiter,
    pub planar_in: [[f32; MAX_CHUNK_FRAMES]; 8],
    pub planar_out: [[f32; MAX_CHUNK_FRAMES]; 8],
    pub proc_calls: u64,
}

impl DtsObject {
    fn new_boxed(session_id: i32, io_id: i32) -> Box<Self> {
        Box::new(Self {
            state: STATE_UNINIT,
            session_id,
            io_id,
            sampling_rate: 48000,
            in_ch_mask: 3, // AUDIO_CHANNEL_OUT_STEREO
            out_ch_mask: 3,
            in_ch_count: 2,
            in_format: AUDIO_FORMAT_PCM_FLOAT,
            out_format: AUDIO_FORMAT_PCM_FLOAT,
            pipeline: ptr::null_mut(),
            iface: DtsPppApiInterface {
                pipeline: ptr::null_mut(),
                get_sizeof: Some(DTS_EaglePipeline_API_GetSizeof),
                create: Some(DTS_EaglePipeline_API_Create),
                destroy: Some(DTS_EaglePipeline_API_Destroy),
                initialize: Some(DTS_EaglePipeline_API_Initialize),
                deinitialize: Some(DTS_EaglePipeline_API_Deinitialize),
                get_param: Some(DTS_EaglePipeline_API_GetParam),
                set_param: Some(DTS_EaglePipeline_API_SetParam),
                process: Some(DTS_EaglePipeline_API_Process),
            },
            limiter: AlignedLimiter([0u8; 4096]),
            planar_in: [[0.0f32; MAX_CHUNK_FRAMES]; 8],
            planar_out: [[0.0f32; MAX_CHUNK_FRAMES]; 8],
            proc_calls: 0,
        })
    }
}

pub static DTS_INTERFACE: EffectInterfaceS = EffectInterfaceS {
    process: Some(dts_process),
    command: Some(dts_command),
    get_descriptor: Some(dts_get_descriptor),
    process_reverse: None,
};

pub fn fill_descriptor(desc: &mut EffectDescriptor) {
    desc.type_uuid = DTS_TYPE_UUID;
    desc.uuid = DTS_IMPL_UUID;
    desc.api_version = EFFECT_CONTROL_API_VERSION;
    desc.flags = EFFECT_DESCRIPTOR_FLAGS;
    desc.cpu_load = 0;
    desc.memory_usage = 0;
    desc.name = [0u8; 64];
    desc.implementor = [0u8; 64];
    let name = b"DTS Audio";
    desc.name[..name.len()].copy_from_slice(name);
    let impl_str = b"Xperi Corp";
    desc.implementor[..impl_str.len()].copy_from_slice(impl_str);
}

pub unsafe fn create_effect_instance(
    uuid: *const EffectUuid,
    session_id: i32,
    io_id: i32,
    p_handle: *mut *mut *const EffectInterfaceS,
) -> i32 {
    if uuid.is_null() || p_handle.is_null() {
        return EINVAL;
    }
    if *uuid != DTS_IMPL_UUID {
        return ENOENT;
    }

    let mut obj = DtsObject::new_boxed(session_id, io_id);
    if session_id != -22 {
        let rc = init_eagle_pipeline(&mut obj);
        if rc < 0 {
            return rc;
        }
    }
    obj.state = STATE_INITIALIZED;

    let obj_ptr = Box::into_raw(obj);
    let handle = Box::new(DtsHandle {
        vtable: &DTS_INTERFACE,
        obj: obj_ptr,
    });
    *p_handle = Box::into_raw(handle) as *mut *const EffectInterfaceS;
    log_info(&format!(
        "DtsAudioLib_Create(session={session_id}, io=0x{io_id:x}) OK"
    ));
    0
}

pub unsafe fn release_effect_instance(handle: *mut *const EffectInterfaceS) -> i32 {
    if handle.is_null() {
        return EINVAL;
    }
    let h = Box::from_raw(handle as *mut DtsHandle);
    if !h.obj.is_null() {
        let mut obj = Box::from_raw(h.obj);
        if !obj.pipeline.is_null() {
            DTS_EaglePipeline_API_Destroy(obj.pipeline);
            obj.pipeline = ptr::null_mut();
            obj.iface.pipeline = ptr::null_mut();
        }
    }
    0
}

unsafe fn init_eagle_pipeline(obj: &mut DtsObject) -> i32 {
    if obj.pipeline.is_null() {
        let rc = DTS_EaglePipeline_API_Create(&mut obj.iface);
        obj.pipeline = obj.iface.pipeline;
        if rc != 0 || obj.pipeline.is_null() {
            log_err(&format!("DTS_EaglePipeline_API_Create failed: {rc}"));
            return EPERM;
        }
    } else {
        let _ = DTS_EaglePipeline_API_Deinitialize(obj.pipeline);
        let rc = DTS_EaglePipeline_API_Initialize(obj.pipeline);
        if rc != 0 {
            log_warn(&format!("DTS_EaglePipeline_API_Initialize returned {rc}"));
        }
    }

    let lic_path = b"/vendor/etc/dts/dts-eagle.lic\0";
    let lic_rc = DTS_Eagle_API_InstallLicense(
        obj.pipeline,
        lic_path.as_ptr() as *const c_char,
        0,
        0,
    );
    with_global_state(|st| {
        st.settings.license_status = lic_rc;
        if let (Some(ver), Some(desc)) = (
            query_eagle_str(obj.pipeline, EAGLE_PARAM_VERSION),
            query_eagle_str(obj.pipeline, EAGLE_PARAM_DESCRIPTION),
        ) {
            st.settings.versions_summary = format!(
                "EagleVersion={ver};EagleDescription={desc};EagleNewMBHLVersion=MbhlV2;EaglePlatformVersion=T1_25-E2_0"
            );
        }
    });
    if lic_rc != 0 {
        log_err(&format!(
            "DTS_Eagle_API_InstallLicense failed with {lic_rc} (check ro.dts.model)"
        ));
        DTS_EaglePipeline_API_Destroy(obj.pipeline);
        obj.pipeline = ptr::null_mut();
        obj.iface.pipeline = ptr::null_mut();
        return lic_rc;
    }

    InitializeDTSLimiterF32(obj.limiter.0.as_mut_ptr());
    let _ = DTS_LimiterF32_InitConstants48k(obj.limiter.0.as_mut_ptr());
    set_eagle_sr_and_mask(obj, 48000, 3);
    0
}

unsafe fn query_eagle_str(pipeline: *mut c_void, id: u32) -> Option<String> {
    let mut ptr_val: *const c_char = ptr::null();
    let rc = DTS_EaglePipeline_API_GetParam(
        pipeline,
        id,
        &mut ptr_val as *mut *const c_char as *mut c_void,
    );
    if rc == 0 && !ptr_val.is_null() {
        Some(CStr::from_ptr(ptr_val).to_string_lossy().into_owned())
    } else {
        None
    }
}

unsafe fn set_eagle_sr_and_mask(obj: &mut DtsObject, sr: u32, ch_mask: u32) {
    if obj.pipeline.is_null() {
        return;
    }
    let sr_pair: [u32; 2] = [0, sr];
    let _ = DTS_EaglePipeline_API_SetParam(
        obj.pipeline,
        EAGLE_PARAM_SR_IN,
        sr_pair.as_ptr().add(1) as *const c_void,
    );

    let dts_mask: u64 = match ch_mask {
        1 => 1,
        0x33 => 0x1f,
        0x3f => 0x3f,
        0x603 => 0x607,
        0x60f => 0x627,
        0x63f => 0x7a7,
        _ => 6, // stereo
    };
    let _ = DTS_EaglePipeline_API_SetParam(
        obj.pipeline,
        EAGLE_PARAM_CH_MASK_IN,
        &dts_mask as *const u64 as *const c_void,
    );
}

unsafe fn configure_effect(obj: &mut DtsObject, cfg: &EffectConfig) -> i32 {
    let in_sr = cfg.input_cfg.sampling_rate;
    let out_sr = cfg.output_cfg.sampling_rate;
    if in_sr == 0 || out_sr == 0 || in_sr != out_sr {
        return EINVAL;
    }
    if cfg.output_cfg.channels != 3 {
        return EINVAL;
    }
    let ch_count = channel_count_from_mask(cfg.input_cfg.channels);
    if !(1..=8).contains(&ch_count) {
        return EINVAL;
    }

    obj.in_format = cfg.input_cfg.format;
    obj.out_format = cfg.output_cfg.format;
    obj.in_ch_mask = cfg.input_cfg.channels;
    obj.out_ch_mask = cfg.output_cfg.channels;
    obj.in_ch_count = ch_count;

    if obj.sampling_rate != in_sr {
        obj.sampling_rate = in_sr;
        if !obj.pipeline.is_null() {
            let _ = match in_sr {
                88200 | 96000 => DTS_LimiterF32_InitConstants96k(obj.limiter.0.as_mut_ptr()),
                176400 | 192000 => DTS_LimiterF32_InitConstants192k(obj.limiter.0.as_mut_ptr()),
                _ => DTS_LimiterF32_InitConstants48k(obj.limiter.0.as_mut_ptr()),
            };
        }
    }
    set_eagle_sr_and_mask(obj, in_sr, cfg.input_cfg.channels);
    with_global_state(|st| st.settings.dirty = true);
    0
}

fn channel_count_from_mask(mask: u32) -> usize {
    let bits = if (mask >> 30) == 2 {
        mask & 0x3fff_ffff
    } else if (mask >> 30) == 0 {
        mask & 0x33ff_ffff
    } else {
        0
    };
    bits.count_ones() as usize
}

pub unsafe extern "C" fn dts_get_descriptor(
    self_handle: *mut *const EffectInterfaceS,
    p_descriptor: *mut EffectDescriptor,
) -> c_int {
    if self_handle.is_null() || p_descriptor.is_null() {
        return EINVAL;
    }
    let h = &*(self_handle as *const DtsHandle);
    if h.obj.is_null() || (*h.obj).state == STATE_UNINIT {
        return EINVAL;
    }
    fill_descriptor(&mut *p_descriptor);
    0
}

pub unsafe extern "C" fn dts_command(
    self_handle: *mut *const EffectInterfaceS,
    cmd_code: u32,
    cmd_size: u32,
    p_cmd_data: *mut c_void,
    reply_size: *mut u32,
    p_reply_data: *mut c_void,
) -> c_int {
    if self_handle.is_null() {
        return EINVAL;
    }
    let h = &*(self_handle as *const DtsHandle);
    if h.obj.is_null() {
        return EINVAL;
    }
    let obj = &mut *h.obj;
    if obj.state == STATE_UNINIT {
        return EINVAL;
    }

    match cmd_code {
        EFFECT_CMD_INIT => {
            if reply_size.is_null() || p_reply_data.is_null() || *reply_size != 4 {
                return EINVAL;
            }
            let rc = if obj.session_id != -22 {
                init_eagle_pipeline(obj)
            } else {
                0
            };
            *(p_reply_data as *mut i32) = rc;
            0
        }
        EFFECT_CMD_SET_CONFIG => {
            if reply_size.is_null()
                || p_reply_data.is_null()
                || p_cmd_data.is_null()
                || cmd_size != std::mem::size_of::<EffectConfig>() as u32
                || *reply_size != 4
            {
                return EINVAL;
            }
            if obj.session_id == -22 {
                *(p_reply_data as *mut i32) = 0;
                return 0;
            }
            let cfg = &*(p_cmd_data as *const EffectConfig);
            *(p_reply_data as *mut i32) = configure_effect(obj, cfg);
            0
        }
        EFFECT_CMD_RESET | EFFECT_CMD_SET_CONFIG_REVERSE | EFFECT_CMD_SET_INPUT_DEVICE => 0,
        EFFECT_CMD_ENABLE => {
            if reply_size.is_null() || p_reply_data.is_null() || *reply_size != 4 {
                return EINVAL;
            }
            if obj.state != STATE_INITIALIZED {
                return -38;
            }
            obj.state = STATE_ENABLED;
            *(p_reply_data as *mut i32) = 0;
            0
        }
        EFFECT_CMD_DISABLE => {
            if reply_size.is_null() || p_reply_data.is_null() || *reply_size != 4 {
                return EINVAL;
            }
            if obj.state != STATE_ENABLED {
                return -38;
            }
            obj.state = STATE_INITIALIZED;
            *(p_reply_data as *mut i32) = 0;
            0
        }
        EFFECT_CMD_SET_PARAM => {
            if reply_size.is_null()
                || p_reply_data.is_null()
                || p_cmd_data.is_null()
                || cmd_size < 16
                || *reply_size != 4
            {
                return EINVAL;
            }
            let ep = &*(p_cmd_data as *const EffectParam);
            if ep.psize != 4 {
                return EINVAL;
            }
            let param_id = ptr::read_unaligned(ep.data.as_ptr() as *const i32);
            let val_ptr = ep.data.as_ptr().add(4);
            *(p_reply_data as *mut i32) = handle_set_param(obj, param_id, val_ptr);
            0
        }
        EFFECT_CMD_SET_PARAM_DEFERRED | EFFECT_CMD_SET_PARAM_COMMIT => 0,
        EFFECT_CMD_GET_PARAM => {
            if reply_size.is_null()
                || p_reply_data.is_null()
                || p_cmd_data.is_null()
                || cmd_size < 16
                || *reply_size < 20
            {
                return EINVAL;
            }
            let psize = ptr::read_unaligned((p_cmd_data as *const u8).add(4) as *const u32);
            let padded = (psize + 3) & !3;
            let header_len = 12 + padded as usize;
            if (*reply_size as usize) < header_len + 4 {
                return EINVAL;
            }
            ptr::copy_nonoverlapping(
                p_cmd_data as *const u8,
                p_reply_data as *mut u8,
                12 + psize as usize,
            );
            let out_base = p_reply_data as *mut u8;
            let p_param = out_base.add(12);
            let p_vsize = out_base.add(8) as *mut u32;
            let p_val = out_base.add(header_len);
            let mut avail_vsize = *reply_size - header_len as u32;
            let status = handle_get_param(obj, p_param, &mut avail_vsize, p_val);
            ptr::write_unaligned(out_base as *mut i32, status);
            ptr::write_unaligned(p_vsize, avail_vsize);
            *reply_size = header_len as u32 + avail_vsize;
            0
        }
        EFFECT_CMD_SET_DEVICE | EFFECT_CMD_SET_AUDIO_MODE => {
            if cmd_size != 4 || p_cmd_data.is_null() {
                return EINVAL;
            }
            if cmd_code == EFFECT_CMD_SET_DEVICE {
                let mask = *(p_cmd_data as *const u32);
                if mask != 0x8000 {
                    with_global_state(|st| {
                        st.active_device_mask = mask;
                        st.settings.dirty = true;
                    });
                }
            }
            0
        }
        EFFECT_CMD_SET_VOLUME => {
            if cmd_size != 8 || p_cmd_data.is_null() {
                return EINVAL;
            }
            0
        }
        EFFECT_CMD_DUMP => {
            if cmd_size == 4 && !p_cmd_data.is_null() {
                let fd = *(p_cmd_data as *const i32);
                if fd >= 0 {
                    let (en, by) = with_global_state(|st| {
                        (
                            if st.settings.hpx_enabled { 'Y' } else { 'N' },
                            if st.settings.bypass_enabled { 'Y' } else { 'N' },
                        )
                    });
                    let mut f = std::mem::ManuallyDrop::new(std::fs::File::from_raw_fd(fd));
                    let _ = writeln!(f, "\t\tDTS Enabled: {en}, DTS Bypass: {by}");
                }
            }
            0
        }
        _ => EINVAL,
    }
}

pub unsafe extern "C" fn dts_process(
    self_handle: *mut *const EffectInterfaceS,
    in_buf: *mut AudioBuffer,
    out_buf: *mut AudioBuffer,
) -> c_int {
    if self_handle.is_null() || in_buf.is_null() || out_buf.is_null() {
        return EINVAL;
    }
    let h = &*(self_handle as *const DtsHandle);
    if h.obj.is_null() {
        return EINVAL;
    }
    let obj = &mut *h.obj;
    if obj.state == STATE_UNINIT {
        return EINVAL;
    }

    let in_b = &*in_buf;
    let out_b = &mut *out_buf;
    if in_b.data.raw.is_null()
        || out_b.data.raw.is_null()
        || in_b.frame_count != out_b.frame_count
    {
        return EINVAL;
    }

    let frames = in_b.frame_count;
    let in_ch = obj.in_ch_count.clamp(1, 8);

    // Sync cache block to Eagle pipeline if dirty
    let (bypass, block_copy) = with_global_state(|st| {
        let bypass = st.settings.bypass_enabled && !st.settings.hpx_enabled;
        let mut copy = None;
        if !bypass && st.settings.dirty && !obj.pipeline.is_null() {
            let idx = st.block_for_device(st.active_device_mask, obj.sampling_rate);
            let blk = st.blocks[idx];
            if !st.has_last_applied || st.last_applied_block != blk {
                st.last_applied_block = blk;
                st.has_last_applied = true;
                copy = Some(blk);
            }
            st.settings.dirty = false;
        }
        (bypass, copy)
    });

    if let Some(blk) = block_copy {
        if !obj.pipeline.is_null() {
            let rc = DTS_EaglePipeline_API_SetParam(
                obj.pipeline,
                EAGLE_PARAM_CTRL_COEFFS_ALL,
                blk[CTRL_COEFFS_OFFSET..].as_ptr() as *const c_void,
            );
            if rc != 0 {
                log_warn(&format!("Eagle SetParam(0x10015217) returned {rc}"));
            }
        }
    }

    if bypass || obj.pipeline.is_null() {
        passthrough_audio(in_b, out_b, obj.in_format, obj.out_format, in_ch);
        return 0;
    }

    let mut offset = 0usize;
    while offset < frames {
        let chunk = (frames - offset).min(MAX_CHUNK_FRAMES);
        deinterleave_to_planar(in_b, offset, chunk, in_ch, obj.in_format, &mut obj.planar_in);

        let mut lim_ptrs: [*mut f32; 8] = [ptr::null_mut(); 8];
        for c in 0..in_ch {
            lim_ptrs[c] = obj.planar_in[c].as_mut_ptr();
        }
        DTSLimiterF32(
            lim_ptrs.as_ptr(),
            in_ch as u32,
            chunk as u32,
            obj.limiter.0.as_mut_ptr(),
        );

        let base_in = obj.planar_in[0].as_ptr();
        let mut in_ptrs: [*const f32; 8] = [base_in; 8];
        for c in 0..in_ch {
            in_ptrs[c] = obj.planar_in[c].as_ptr();
        }

        let base_out = obj.planar_out[0].as_mut_ptr();
        let mut out_ptrs: [*mut f32; 8] = [base_out; 8];
        out_ptrs[0] = obj.planar_out[0].as_mut_ptr();
        out_ptrs[1] = obj.planar_out[1].as_mut_ptr();

        let rc = DTS_EaglePipeline_API_Process(
            obj.pipeline,
            in_ptrs.as_ptr(),
            in_ch as u32,
            0,
            out_ptrs.as_ptr(),
            2,
            2,
            chunk as u32,
        );
        if rc != 0 {
            log_warn(&format!("DTS_EaglePipeline_API_Process returned {rc}"));
            passthrough_audio(in_b, out_b, obj.in_format, obj.out_format, in_ch);
            return 0;
        }

        interleave_from_planar(&obj.planar_out, out_b, offset, chunk, obj.out_format);
        offset += chunk;
    }

    obj.proc_calls = obj.proc_calls.wrapping_add(1);
    0
}

unsafe fn deinterleave_to_planar(
    in_b: &AudioBuffer,
    frame_offset: usize,
    frames: usize,
    channels: usize,
    fmt: u8,
    planar: &mut [[f32; MAX_CHUNK_FRAMES]; 8],
) {
    let base = frame_offset * channels;
    match fmt {
        AUDIO_FORMAT_PCM_16_BIT => {
            let src = slice::from_raw_parts(in_b.data.s16_ptr, in_b.frame_count * channels);
            for f in 0..frames {
                let idx = base + f * channels;
                for c in 0..channels {
                    planar[c][f] = src[idx + c] as f32 * (1.0 / 32768.0);
                }
            }
        }
        AUDIO_FORMAT_PCM_32_BIT => {
            let src = slice::from_raw_parts(in_b.data.s32_ptr, in_b.frame_count * channels);
            for f in 0..frames {
                let idx = base + f * channels;
                for c in 0..channels {
                    planar[c][f] = src[idx + c] as f32 * (1.0 / 2147483648.0);
                }
            }
        }
        _ => {
            let src = slice::from_raw_parts(in_b.data.f32_ptr, in_b.frame_count * channels);
            for f in 0..frames {
                let idx = base + f * channels;
                for c in 0..channels {
                    planar[c][f] = src[idx + c];
                }
            }
        }
    }
}

unsafe fn interleave_from_planar(
    planar: &[[f32; MAX_CHUNK_FRAMES]; 8],
    out_b: &mut AudioBuffer,
    frame_offset: usize,
    frames: usize,
    fmt: u8,
) {
    let base = frame_offset * 2;
    match fmt {
        AUDIO_FORMAT_PCM_16_BIT => {
            let dst = slice::from_raw_parts_mut(out_b.data.s16_ptr, out_b.frame_count * 2);
            for f in 0..frames {
                let l = (planar[0][f].clamp(-1.0, 1.0) * 32767.0) as i16;
                let r = (planar[1][f].clamp(-1.0, 1.0) * 32767.0) as i16;
                dst[base + f * 2] = l;
                dst[base + f * 2 + 1] = r;
            }
        }
        AUDIO_FORMAT_PCM_32_BIT => {
            let dst = slice::from_raw_parts_mut(out_b.data.s32_ptr, out_b.frame_count * 2);
            for f in 0..frames {
                let l = (planar[0][f].clamp(-1.0, 1.0) * 2147483647.0) as i32;
                let r = (planar[1][f].clamp(-1.0, 1.0) * 2147483647.0) as i32;
                dst[base + f * 2] = l;
                dst[base + f * 2 + 1] = r;
            }
        }
        _ => {
            let dst = slice::from_raw_parts_mut(out_b.data.f32_ptr, out_b.frame_count * 2);
            for f in 0..frames {
                dst[base + f * 2] = planar[0][f];
                dst[base + f * 2 + 1] = planar[1][f];
            }
        }
    }
}

unsafe fn passthrough_audio(
    in_b: &AudioBuffer,
    out_b: &mut AudioBuffer,
    in_fmt: u8,
    out_fmt: u8,
    in_ch: usize,
) {
    let frames = in_b.frame_count;
    if in_fmt == out_fmt && in_ch == 2 {
        let sample_bytes = match in_fmt {
            AUDIO_FORMAT_PCM_16_BIT => 2,
            _ => 4,
        };
        ptr::copy_nonoverlapping(
            in_b.data.u8_ptr,
            out_b.data.u8_ptr,
            frames * 2 * sample_bytes,
        );
        return;
    }
    let mut tmp = [[0.0f32; MAX_CHUNK_FRAMES]; 8];
    let mut offset = 0;
    while offset < frames {
        let chunk = (frames - offset).min(MAX_CHUNK_FRAMES);
        deinterleave_to_planar(in_b, offset, chunk, in_ch, in_fmt, &mut tmp);
        if in_ch == 1 {
            let (ch0, ch1) = tmp.split_at_mut(1);
            ch1[0][..chunk].copy_from_slice(&ch0[0][..chunk]);
        }
        interleave_from_planar(&tmp, out_b, offset, chunk, out_fmt);
        offset += chunk;
    }
}
