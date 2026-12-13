use engine_audio::{AudioBus, LiveAudioMixer, StereoBuffer};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Default)]
pub(crate) struct ActionSounds {
    clips: BTreeMap<String, (StereoBuffer, f32)>,
    right: bool,
}

impl ActionSounds {
    pub fn load(content: &Path) -> Result<Self, String> {
        let config = content.join("Data/action_sounds.json");
        if !config.exists() {
            return Ok(Self::default());
        }
        let bytes = std::fs::read(config).map_err(|e| e.to_string())?;
        let entries: BTreeMap<String, (String, f32)> =
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let root = content
            .join("Audio")
            .canonicalize()
            .map_err(|e| e.to_string())?;
        let mut sounds = Self::default();
        for (tag, (name, gain)) in entries {
            let path = root
                .join(name)
                .canonicalize()
                .map_err(|e| format!("{tag}: {e}"))?;
            if !path.starts_with(&root) || !(0.0..=1.0).contains(&gain) {
                return Err(format!("Invalid sound entry {tag}"));
            }
            let decoded = engine_audio::streaming::decode_audio_file(&path)
                .map_err(|e| format!("{tag}: {e}"))?;
            let mut buffer = StereoBuffer {
                left: decoded.left,
                right: decoded.right,
                sample_rate: decoded.sample_rate,
                peak_l: 0.0,
                peak_r: 0.0,
            };
            buffer.update_peaks();
            sounds.clips.insert(tag, (buffer, gain));
        }
        Ok(sounds)
    }

    pub fn play(&self, mixer: &LiveAudioMixer, tag: &str, volume: f32, pitch: f32) -> bool {
        let Some((clip, gain)) = self.clips.get(tag) else {
            return false;
        };
        let level = (volume * gain).clamp(0.0, 1.0);
        if level > 0.005 {
            mixer.play_stereo_buffer_pitched(clip, AudioBus::Sfx, level, level, pitch);
        }
        true
    }

    pub fn step(&mut self, mixer: &LiveAudioMixer, volume: f32, sprinting: bool) -> bool {
        let tag = if self.right {
            "footstep.right"
        } else {
            "footstep.left"
        };
        self.right = !self.right;
        self.play(mixer, tag, volume, if sprinting { 1.07 } else { 1.0 })
    }
}
