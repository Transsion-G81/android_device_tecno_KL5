#![allow(dead_code)]

use std::fs;
use std::path::Path;
use std::sync::Mutex;

use crate::ffi::{log_info, log_warn};

pub const BLOCK_SIZE: usize = 0x1cfc; // 7420 bytes
pub const CTRL_COEFFS_OFFSET: usize = 0x14; // 7400 bytes payload starting at +0x14

// Offsets inside a 7420-byte block (verified against libdtsaudio.so DtsCache)
const OFF_DIALOG_ENABLE: usize = 0x1c;
const OFF_DIALOG_SLIDER: usize = 0x20;
const OFF_STEREO_MODE: usize = 0x54;
const OFF_BASS_ENABLE: usize = 0xbc;
const OFF_BASS_LEVEL: usize = 0xc4;
const OFF_GEQ_ENABLE: usize = 0xdc;
const OFF_GEQ_HEADROOM: usize = 0xe0;
const OFF_GEQ_5BAND_GAINS: usize = 0xe6; // 5 * u16 (10 bytes)
const OFF_TREBLE_ENABLE: usize = 0xe0; // shared control / treble table at 0xe6..0xf8

const DTS_ETC_DIR: &str = "/vendor/etc/dts";
const DTS_STATE_PATH: &str = "/data/vendor/audio/dts/dts_rust_state.bin";

#[derive(Copy, Clone, Eq, PartialEq)]
pub enum CacheBlockIdx {
    Speaker48 = 0,
    LineOut48 = 1,
    Bt44 = 2,
    Bt48 = 3,
    Usb44 = 4,
    Usb48 = 5,
}

#[derive(Clone)]
pub struct DtsSettings {
    pub hpx_enabled: bool,
    pub bypass_enabled: bool,
    pub content_mode: i32, // 3=music, 4=movie, 6=game
    pub stereo_mode: [[i32; 10]; 4],
    pub bass_enable: [[bool; 10]; 4],
    pub treble_enable: [[bool; 10]; 4],
    pub dialog_enable: [[bool; 10]; 4],
    pub geq_enabled: bool,
    pub geq_5band_gains: [u16; 5],
    pub product_type: i32,
    pub license_status: i32, // 0 = valid
    pub versions_summary: String,
    pub customer_cfg: String,
    pub dirty: bool,
}

impl Default for DtsSettings {
    fn default() -> Self {
        Self {
            hpx_enabled: false,
            bypass_enabled: true,
            content_mode: 3, // MUSIC
            stereo_mode: [[3; 10]; 4],
            bass_enable: [[false; 10]; 4],
            treble_enable: [[false; 10]; 4],
            dialog_enable: [[false; 10]; 4],
            geq_enabled: false,
            geq_5band_gains: [4096; 5], // Q12 unity = 0 dB
            product_type: 2,
            license_status: 0,
            versions_summary: String::from(
                "EagleVersion=2.x;EagleDescription=DTS Audio (Rust);EagleNewMBHLVersion=MbhlV2;EaglePlatformVersion=T1_25-E2_0",
            ),
            customer_cfg: String::new(),
            dirty: true,
        }
    }
}

pub struct DtsState {
    pub settings: DtsSettings,
    pub blocks: [[u8; BLOCK_SIZE]; 6],
    pub active_device_mask: u32,
    pub last_applied_block: [u8; BLOCK_SIZE],
    pub has_last_applied: bool,
}

impl DtsState {
    pub fn new() -> Self {
        let mut s = Self {
            settings: DtsSettings::default(),
            blocks: [[0u8; BLOCK_SIZE]; 6],
            active_device_mask: 0x2,
            last_applied_block: [0u8; BLOCK_SIZE],
            has_last_applied: false,
        };
        s.load_customer_cfg();
        s.load_persisted();
        s.reload_content_mode_blocks(if s.settings.hpx_enabled {
            s.settings.content_mode
        } else {
            2
        });
        s.apply_settings_to_cache();
        s
    }

    pub fn load_customer_cfg(&mut self) {
        let path = Path::new(DTS_ETC_DIR).join("customer.cfg");
        if let Ok(text) = fs::read_to_string(path) {
            self.settings.customer_cfg = text;
        }
    }

    fn load_persisted(&mut self) {
        let Ok(bytes) = fs::read(DTS_STATE_PATH) else {
            return;
        };
        if bytes.len() < 16 || &bytes[0..4] != b"DTSR" {
            return;
        }
        self.settings.hpx_enabled = bytes[4] != 0;
        self.settings.bypass_enabled = bytes[5] != 0;
        self.settings.geq_enabled = bytes[6] != 0;
        self.settings.content_mode = i32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        if bytes.len() >= 26 {
            for i in 0..5 {
                let off = 12 + i * 2;
                self.settings.geq_5band_gains[i] = u16::from_le_bytes([bytes[off], bytes[off + 1]]);
            }
        }
    }

    pub fn save_persisted(&self) {
        let mut buf = [0u8; 32];
        buf[0..4].copy_from_slice(b"DTSR");
        buf[4] = u8::from(self.settings.hpx_enabled);
        buf[5] = u8::from(self.settings.bypass_enabled);
        buf[6] = u8::from(self.settings.geq_enabled);
        buf[8..12].copy_from_slice(&self.settings.content_mode.to_le_bytes());
        for i in 0..5 {
            let off = 12 + i * 2;
            buf[off..off + 2].copy_from_slice(&self.settings.geq_5band_gains[i].to_le_bytes());
        }
        let _ = fs::write(DTS_STATE_PATH, buf);
    }

    pub fn reload_content_mode_blocks(&mut self, mode: i32) {
        let prefix = match mode {
            2 => "off",
            4 => "movie",
            5 | 6 => "games", // Fix: map both game1(6) and legacy 5 to games_*
            _ => "music",
        };
        let spk_name = format!("{prefix}_speaker48");
        if Self::load_tuning_file(&spk_name, &mut self.blocks[CacheBlockIdx::Speaker48 as usize]) {
            log_info(&format!("dtscache: loaded {spk_name}"));
        } else if mode == 2 {
            // Fallback to music_speaker48 if off_speaker48 missing
            let _ = Self::load_tuning_file(
                "music_speaker48",
                &mut self.blocks[CacheBlockIdx::Speaker48 as usize],
            );
        }

        if mode != 2 {
            let acc44 = format!("{prefix}_accessory44");
            let acc48 = format!("{prefix}_accessory48");
            let mut tmp44 = [0u8; BLOCK_SIZE];
            let mut tmp48 = [0u8; BLOCK_SIZE];
            if Self::load_tuning_file(&acc44, &mut tmp44) {
                self.blocks[CacheBlockIdx::Bt44 as usize] = tmp44;
                self.blocks[CacheBlockIdx::Usb44 as usize] = tmp44;
            }
            if Self::load_tuning_file(&acc48, &mut tmp48) {
                self.blocks[CacheBlockIdx::LineOut48 as usize] = tmp48;
                self.blocks[CacheBlockIdx::Bt48 as usize] = tmp48;
                self.blocks[CacheBlockIdx::Usb48 as usize] = tmp48;
            }
        }
        self.settings.dirty = true;
    }

    fn load_tuning_file(name: &str, dst: &mut [u8; BLOCK_SIZE]) -> bool {
        let path = Path::new(DTS_ETC_DIR).join(name);
        match fs::read(&path) {
            Ok(data) if data.len() >= BLOCK_SIZE => {
                dst.copy_from_slice(&data[..BLOCK_SIZE]);
                true
            }
            Ok(data) => {
                log_warn(&format!(
                    "dtscache: {} too short ({} bytes)",
                    path.display(),
                    data.len()
                ));
                false
            }
            Err(e) => {
                log_warn(&format!("dtscache: failed to read {}: {e}", path.display()));
                false
            }
        }
    }

    pub fn apply_settings_to_cache(&mut self) {
        let mode_idx = (self.settings.content_mode.clamp(0, 9)) as usize;
        for b in 0..6 {
            let route_idx = match b {
                0 => 0,     // SPEAKER
                1 => 1,     // LINE_OUT
                2 | 3 => 2, // BLUETOOTH
                _ => 3,     // USB
            };
            let stereo = self.settings.stereo_mode[route_idx][mode_idx];
            Self::write_i32(&mut self.blocks[b], OFF_STEREO_MODE, stereo);

            let bass_on = i32::from(self.settings.bass_enable[route_idx][mode_idx]);
            Self::write_i32(&mut self.blocks[b], OFF_BASS_ENABLE, bass_on);
            if bass_on != 0 && Self::read_i32(&self.blocks[b], OFF_BASS_LEVEL) == 0 {
                Self::write_i32(&mut self.blocks[b], OFF_BASS_LEVEL, 50);
            }

            let dialog_on = i32::from(self.settings.dialog_enable[route_idx][mode_idx]);
            Self::write_i32(&mut self.blocks[b], OFF_DIALOG_ENABLE, dialog_on);
            if dialog_on != 0 && Self::read_i16(&self.blocks[b], OFF_DIALOG_SLIDER) == 0 {
                Self::write_i16(&mut self.blocks[b], OFF_DIALOG_SLIDER, 50);
            }

            let geq_on = i32::from(self.settings.geq_enabled);
            Self::write_i32(&mut self.blocks[b], OFF_GEQ_ENABLE, geq_on);
            for band in 0..5 {
                let g = if self.settings.geq_enabled {
                    self.settings.geq_5band_gains[band]
                } else {
                    4096
                };
                Self::write_u16(&mut self.blocks[b], OFF_GEQ_5BAND_GAINS + band * 2, g);
            }
        }
        self.settings.dirty = true;
    }

    pub fn block_for_device(&self, device_mask: u32, sample_rate: u32) -> usize {
        if (device_mask & 0x0040_0002) != 0 || (device_mask & 0x0000_8000) != 0 {
            CacheBlockIdx::Speaker48 as usize
        } else if (device_mask & 0x0022_000c) != 0 {
            CacheBlockIdx::LineOut48 as usize
        } else if (device_mask & 0x0000_03f0) != 0 {
            if sample_rate < 48000 {
                CacheBlockIdx::Bt44 as usize
            } else {
                CacheBlockIdx::Bt48 as usize
            }
        } else if (device_mask & 0x0400_6000) != 0 {
            if sample_rate < 48000 {
                CacheBlockIdx::Usb44 as usize
            } else {
                CacheBlockIdx::Usb48 as usize
            }
        } else {
            CacheBlockIdx::Speaker48 as usize
        }
    }

    fn read_i32(buf: &[u8; BLOCK_SIZE], off: usize) -> i32 {
        i32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
    }

    fn write_i32(buf: &mut [u8; BLOCK_SIZE], off: usize, v: i32) {
        buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn read_i16(buf: &[u8; BLOCK_SIZE], off: usize) -> i16 {
        i16::from_le_bytes([buf[off], buf[off + 1]])
    }

    fn write_i16(buf: &mut [u8; BLOCK_SIZE], off: usize, v: i16) {
        buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }

    fn write_u16(buf: &mut [u8; BLOCK_SIZE], off: usize, v: u16) {
        buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }
}

static GLOBAL_STATE: Mutex<Option<DtsState>> = Mutex::new(None);

pub fn with_global_state<R>(f: impl FnOnce(&mut DtsState) -> R) -> R {
    let mut guard = GLOBAL_STATE.lock().unwrap_or_else(|e| e.into_inner());
    let state = guard.get_or_insert_with(DtsState::new);
    f(state)
}
