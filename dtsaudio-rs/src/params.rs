#![allow(dead_code)]

use std::ffi::c_void;
use std::slice;

use crate::cache::with_global_state;
use crate::effect::DtsObject;
use crate::ffi::{
    log_info, EAGLE_PARAM_FLUSH_CIRCULAR, EAGLE_PARAM_FLUSH_INTERNAL, EINVAL, ENOSYS,
};

const STRING_LEN_QUERY_MAGIC: i32 = 0x0a0b_0b0a;

pub unsafe fn handle_get_param(
    _obj: *mut DtsObject,
    p_param: *const u8,
    p_vsize: *mut u32,
    p_val: *mut u8,
) -> i32 {
    if p_param.is_null() || p_vsize.is_null() || p_val.is_null() {
        return EINVAL;
    }
    let param_id = read_i32_unaligned(p_param);
    let arg1 = read_i32_unaligned(p_param.add(4));
    let arg2 = read_i32_unaligned(p_param.add(8));

    with_global_state(|st| {
        let s = &st.settings;
        match param_id {
            0 => write_u32_reply(p_vsize, p_val, u32::from(s.hpx_enabled)),
            4 => write_string_reply(arg1, p_vsize, p_val, &s.versions_summary),
            6 => write_u32_reply(p_vsize, p_val, u32::from(s.geq_enabled)),
            12 => write_u32_reply(p_vsize, p_val, s.license_status as u32),
            15 => write_string_reply(arg1, p_vsize, p_val, &s.customer_cfg),
            200 => {
                let r = (arg1 as usize).min(3);
                let m = (arg2 as usize).min(9);
                write_u32_reply(p_vsize, p_val, s.stereo_mode[r][m] as u32)
            }
            211 => {
                let r = (arg1 as usize).min(3);
                let m = (arg2 as usize).min(9);
                write_u32_reply(p_vsize, p_val, u32::from(s.bass_enable[r][m]))
            }
            213 => {
                let r = (arg1 as usize).min(3);
                let m = (arg2 as usize).min(9);
                write_u32_reply(p_vsize, p_val, u32::from(s.treble_enable[r][m]))
            }
            215 => {
                let r = (arg1 as usize).min(3);
                let m = (arg2 as usize).min(9);
                write_u32_reply(p_vsize, p_val, u32::from(s.dialog_enable[r][m]))
            }
            219 => {
                if *p_vsize < 20 {
                    return EINVAL;
                }
                for (i, &g) in s.geq_5band_gains.iter().enumerate() {
                    write_u32_unaligned(p_val.add(i * 4), g as u32);
                }
                *p_vsize = 20;
                0
            }
            222 => write_u32_reply(p_vsize, p_val, s.content_mode as u32),
            0x1006 => write_u32_reply(p_vsize, p_val, u32::from(s.bypass_enabled)),
            0x1007 => write_u32_reply(p_vsize, p_val, s.product_type as u32),
            _ => ENOSYS,
        }
    })
}

pub unsafe fn handle_set_param(obj: *mut DtsObject, param_id: i32, p_val: *const u8) -> i32 {
    if p_val.is_null() {
        return EINVAL;
    }
    let v0 = read_i32_unaligned(p_val);

    with_global_state(|st| match param_id {
        1 => {
            let enabled = v0 != 0;
            st.settings.hpx_enabled = enabled;
            let target_mode = if enabled { st.settings.content_mode } else { 2 };
            st.reload_content_mode_blocks(target_mode);
            if enabled {
                st.apply_settings_to_cache();
            }
            st.save_persisted();
            log_info(&format!("SET_ENABLED({v0})"));
            0
        }
        5 => {
            st.settings.geq_enabled = v0 != 0;
            st.apply_settings_to_cache();
            st.save_persisted();
            0
        }
        201 => {
            let r = (v0 as usize).min(3);
            let m = (read_i32_unaligned(p_val.add(4)) as usize).min(9);
            let mode = read_i32_unaligned(p_val.add(8));
            st.settings.stereo_mode[r][m] = mode;
            st.apply_settings_to_cache();
            st.save_persisted();
            0
        }
        210 => {
            let r = (v0 as usize).min(3);
            let m = (read_i32_unaligned(p_val.add(4)) as usize).min(9);
            let en = read_i32_unaligned(p_val.add(8)) != 0;
            st.settings.bass_enable[r][m] = en;
            st.apply_settings_to_cache();
            st.save_persisted();
            0
        }
        212 => {
            let r = (v0 as usize).min(3);
            let m = (read_i32_unaligned(p_val.add(4)) as usize).min(9);
            let en = read_i32_unaligned(p_val.add(8)) != 0;
            st.settings.treble_enable[r][m] = en;
            st.apply_settings_to_cache();
            st.save_persisted();
            0
        }
        214 => {
            let r = (v0 as usize).min(3);
            let m = (read_i32_unaligned(p_val.add(4)) as usize).min(9);
            let en = read_i32_unaligned(p_val.add(8)) != 0;
            st.settings.dialog_enable[r][m] = en;
            st.apply_settings_to_cache();
            st.save_persisted();
            0
        }
        218 => {
            for i in 0..5 {
                let g = read_i32_unaligned(p_val.add(i * 4)).clamp(0, 0x7fff) as u16;
                st.settings.geq_5band_gains[i] = g;
            }
            st.apply_settings_to_cache();
            st.save_persisted();
            0
        }
        221 => {
            if v0 == 2 || !(1..=9).contains(&v0) {
                return EINVAL;
            }
            st.settings.content_mode = v0;
            if st.settings.hpx_enabled {
                st.reload_content_mode_blocks(v0);
                st.apply_settings_to_cache();
            }
            st.save_persisted();
            0
        }
        0x1005 => {
            let mask = v0 as u32;
            if mask != 0x8000 {
                st.active_device_mask = mask;
            }
            st.settings.dirty = true;
            0
        }
        0x1006 => {
            if !(0..=1).contains(&v0) {
                return EINVAL;
            }
            if v0 == 0 && !obj.is_null() {
                let pipeline = (*obj).pipeline;
                if !pipeline.is_null() {
                    let mut zero: u32 = 0;
                    if let Some(set_fn) = (*obj).iface.set_param {
                        set_fn(
                            pipeline,
                            EAGLE_PARAM_FLUSH_CIRCULAR,
                            &mut zero as *mut u32 as *const c_void,
                        );
                        set_fn(
                            pipeline,
                            EAGLE_PARAM_FLUSH_INTERNAL,
                            &mut zero as *mut u32 as *const c_void,
                        );
                    }
                }
            }
            st.settings.bypass_enabled = v0 != 0;
            st.save_persisted();
            0
        }
        _ => ENOSYS,
    })
}

unsafe fn write_u32_reply(p_vsize: *mut u32, p_val: *mut u8, val: u32) -> i32 {
    if *p_vsize < 4 {
        return EINVAL;
    }
    write_u32_unaligned(p_val, val);
    *p_vsize = 4;
    0
}

unsafe fn write_string_reply(arg1: i32, p_vsize: *mut u32, p_val: *mut u8, text: &str) -> i32 {
    let bytes = text.as_bytes();
    let len_with_nul = (bytes.len() + 1) as u32;
    if arg1 == STRING_LEN_QUERY_MAGIC {
        return write_u32_reply(p_vsize, p_val, len_with_nul);
    }
    let cap = *p_vsize as usize;
    if cap == 0 {
        return EINVAL;
    }
    let copy_len = bytes.len().min(cap - 1);
    let dst = slice::from_raw_parts_mut(p_val, cap);
    dst[..copy_len].copy_from_slice(&bytes[..copy_len]);
    dst[copy_len] = 0;
    *p_vsize = (copy_len + 1) as u32;
    0
}

unsafe fn read_i32_unaligned(ptr: *const u8) -> i32 {
    let mut b = [0u8; 4];
    std::ptr::copy_nonoverlapping(ptr, b.as_mut_ptr(), 4);
    i32::from_le_bytes(b)
}

unsafe fn write_u32_unaligned(ptr: *mut u8, v: u32) {
    let b = v.to_le_bytes();
    std::ptr::copy_nonoverlapping(b.as_ptr(), ptr, 4);
}
