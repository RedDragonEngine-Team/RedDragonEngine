//! Audio Device Abstraction, Enumeration, Hot-Swap & Headless Fallback (`engine_audio::device`) — §3.

use cpal::traits::{DeviceTrait, HostTrait};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceDescriptor {
    pub name: String,
    pub is_default: bool,
    pub is_input: bool,
    pub default_sample_rate: u32,
    pub channels: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioBackendStatus {
    HardwareActive,
    NullHeadlessFallback,
    RecoveredFromDeviceError,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceConfig {
    pub preferred_output_device: Option<String>,
    pub sample_rate_hz: u32,
    pub buffer_frames: u32,
    pub channels: u16,
}

impl Default for AudioDeviceConfig {
    fn default() -> Self {
        Self {
            preferred_output_device: None,
            sample_rate_hz: 44_100,
            buffer_frames: 512,
            channels: 2,
        }
    }
}

pub fn enumerate_output_devices() -> Vec<AudioDeviceDescriptor> {
    let host = cpal::default_host();
    let def_name = host
        .default_output_device()
        .and_then(|d| d.name().ok())
        .unwrap_or_default();
    let mut out = Vec::new();
    if let Ok(devs) = host.output_devices() {
        for d in devs {
            if let Ok(name) = d.name() {
                let (sr, ch) = d
                    .default_output_config()
                    .map(|c| (c.sample_rate().0, c.channels()))
                    .unwrap_or((44_100, 2));
                out.push(AudioDeviceDescriptor {
                    is_default: name == def_name,
                    name,
                    is_input: false,
                    default_sample_rate: sr,
                    channels: ch,
                });
            }
        }
    }
    out
}

pub fn enumerate_input_devices() -> Vec<AudioDeviceDescriptor> {
    let host = cpal::default_host();
    let def_name = host
        .default_input_device()
        .and_then(|d| d.name().ok())
        .unwrap_or_default();
    let mut out = Vec::new();
    if let Ok(devs) = host.input_devices() {
        for d in devs {
            if let Ok(name) = d.name() {
                let (sr, ch) = d
                    .default_input_config()
                    .map(|c| (c.sample_rate().0, c.channels()))
                    .unwrap_or((44_100, 1));
                out.push(AudioDeviceDescriptor {
                    is_default: name == def_name,
                    name,
                    is_input: true,
                    default_sample_rate: sr,
                    channels: ch,
                });
            }
        }
    }
    out
}

pub fn select_output_device(preferred_name: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if let Some(target) = preferred_name {
        if let Ok(mut devs) = host.output_devices() {
            if let Some(found) = devs.find(|d| d.name().map(|n| n == target).unwrap_or(false)) {
                return Some(found);
            }
        }
    }
    host.default_output_device()
}
