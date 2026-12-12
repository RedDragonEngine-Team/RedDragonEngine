use super::RenderSettings;
use engine_render::color_grading::PhysicalCameraSettings;
use engine_render::dragon_gi::{AuthoredGiVolume, DragonGiSettings, GiVolumePresetKind};
use engine_render::restir_di::{RestirDiConfig, RestirDiMode};
use glam::Vec3;
use std::path::PathBuf;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Transport {
    gi: DragonGiSettings,
    pub(super) di: RestirDiConfig,
    denoise: bool,
    contact: bool,
    physical: bool,
    camera: PhysicalCameraSettings,
    #[serde(skip)]
    pub(super) changed: bool,
}

impl Default for Transport {
    fn default() -> Self {
        Self::read(&RenderSettings::default(), RestirDiConfig::default())
    }
}

impl Transport {
    pub(super) fn read(s: &RenderSettings, di: RestirDiConfig) -> Self {
        Self {
            gi: s.dragon_gi.clone(),
            di,
            denoise: s.rtx_temporal_denoise,
            contact: s.contact_shadows_enabled,
            physical: s.use_physical_camera,
            camera: s.physical_camera,
            changed: false,
        }
    }

    pub(super) fn apply(&self, s: &mut RenderSettings) {
        s.dragon_gi.clone_from(&self.gi);
        s.rtx_temporal_denoise = self.denoise;
        s.contact_shadows_enabled = self.contact;
        s.use_physical_camera = self.physical;
        s.physical_camera = self.camera;
    }

    fn preset(&mut self, probes: u32, candidates: u32, taps: u32, reference: bool) {
        self.gi.max_probes_per_frame = probes;
        self.gi.max_probe_rays_per_frame = probes * 32;
        self.gi.adaptive_scheduler_enabled = !reference;
        self.gi.multi_bounce_count = if probes < 64 { 1 } else { 2 };
        self.di.mode = if reference {
            RestirDiMode::Reference
        } else {
            RestirDiMode::Restir
        };
        self.di.candidates = candidates;
        self.di.spatial_taps = taps;
        self.di.visibility_rays = true;
        self.denoise = true;
        self.changed = true;
    }

    fn path() -> Result<PathBuf, String> {
        let home = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA non disponibile")?;
        Ok(PathBuf::from(home)
            .join("RedDragonEngine")
            .join("studio-transport-v1.json"))
    }

    fn save(&self) -> Result<String, String> {
        let path = Self::path()?;
        let data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&path, data).map_err(|e| e.to_string())?;
        Ok(format!("Profilo salvato in {}", path.display()))
    }

    fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut next: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let g = &next.gi;
        let c = &next.camera;
        if !(8..=2048).contains(&g.max_probes_per_frame)
            || !(256..=65536).contains(&g.max_probe_rays_per_frame)
            || !(1..=32).contains(&next.di.candidates)
            || next.di.spatial_taps > 8
            || !(0.0..=0.97).contains(&g.hysteresis)
            || !(g.near_spacing_m > 0.0
                && g.near_spacing_m < g.mid_spacing_m
                && g.mid_spacing_m < g.far_spacing_m)
            || !(c.iso > 0.0 && c.aperture_fstop > 0.0 && c.shutter_speed_s > 0.0)
            || g.authored_volumes
                .iter()
                .any(|v| v.half_extents.iter().any(|x| *x <= 0.0))
        {
            return Err("Parametri di trasporto fuori intervallo".into());
        }
        next.changed = true;
        Ok(next)
    }

    fn load(&mut self) -> Result<String, String> {
        let data = std::fs::read(Self::path()?).map_err(|e| e.to_string())?;
        *self = Self::decode(&data)?;
        Ok("Profilo di trasporto caricato".into())
    }

    pub(super) fn draw(&mut self, ui: &mut egui::Ui, eye: Vec3, status: &mut String) {
        ui.menu_button("Trasporto luce", |ui| {
            ui.set_min_width(320.0);
            egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                ui.label("Budget DragonGI e luci oltre le prime 64");
                ui.horizontal_wrapped(|ui| {
                    for (label, probes, candidates, taps) in [
                        ("Low", 32, 4, 1), ("Medium", 64, 8, 2), ("High", 96, 16, 4),
                        ("Ultra", 192, 32, 6), ("Reference", 512, 32, 8),
                    ] {
                        if ui.button(label).clicked() {
                            self.preset(probes, candidates, taps, label == "Reference");
                        }
                    }
                });
                ui.small("Reference somma le luci entro il limite configurato. Non equivale al Path Tracer.");
                ui.separator();
                let mut changed = false;
                macro_rules! toggle {
                    ($ui:expr,$field:expr,$text:expr) => {
                        changed |= $ui.checkbox(&mut $field, $text).changed()
                    };
                }
                macro_rules! slider {
                    ($ui:expr,$field:expr,$range:expr,$text:expr) => {
                        changed |= $ui.add(egui::Slider::new(&mut $field, $range).text($text)).changed()
                    };
                }
                toggle!(ui, self.denoise, "Denoising temporale RTX");
                toggle!(ui, self.contact, "Ombre di contatto");
                ui.collapsing("Camera fisica", |ui| {
                    toggle!(ui, self.physical, "Usa esposizione fisica");
                    ui.add_enabled_ui(self.physical, |ui| {
                        slider!(ui, self.camera.iso, 25.0..=12800.0, "ISO");
                        slider!(ui, self.camera.aperture_fstop, 0.7..=32.0, "Diaframma f/");
                        changed |= ui.add(egui::Slider::new(&mut self.camera.shutter_speed_s,
                            0.000125..=1.0).logarithmic(true).text("Otturatore (s)")).changed();
                        slider!(ui, self.camera.exposure_compensation_ev, -8.0..=8.0, "Compensazione EV");
                    });
                });
                ui.collapsing("ReSTIR DI · RTX", |ui| {
                    for (mode, label) in [(RestirDiMode::Off,"Solo 64 luci"),
                        (RestirDiMode::Restir,"ReSTIR DI"),(RestirDiMode::Reference,"Somma esplicita")] {
                        changed |= ui.radio_value(&mut self.di.mode,mode,label).changed();
                    }
                    if self.di.mode == RestirDiMode::Restir {
                        slider!(ui, self.di.candidates, 1..=32, "Candidati");
                        slider!(ui, self.di.spatial_taps, 0..=8, "Campioni spaziali");
                        toggle!(ui, self.di.temporal_reuse,"Riuso temporale");
                        toggle!(ui, self.di.use_light_grid,"Griglia luci");
                    }
                    toggle!(ui, self.di.emissive_proxies,"Proxy emissivi");
                    if self.di.emissive_proxies {
                        toggle!(ui, self.di.emissive_nee_filter,"Filtro hit emissivi con NEE");
                    }
                });
                ui.collapsing("DragonGI · sonde e cache", |ui| {
                    let g = &mut self.gi;
                    toggle!(ui, g.clipmaps_enabled,"Clipmap");
                    toggle!(ui, g.relocation_enabled,"Ricollocazione");
                    toggle!(ui, g.classification_enabled,"Classificazione");
                    toggle!(ui, g.anti_leak_visibility_enabled,"Visibilità anti-leak");
                    toggle!(ui, g.radiance_cache_enabled,"Radiance Cache");
                    toggle!(ui, g.adaptive_scheduler_enabled,"Budget adattivo");
                    if g.adaptive_scheduler_enabled {
                        slider!(ui, g.target_gi_gpu_ms, 0.0..=8.0, "Obiettivo GPU (ms)");
                    }
                    if ui.add(egui::Slider::new(&mut g.max_probes_per_frame,8..=2048).text("Sonde/frame")).changed() {
                        g.max_probe_rays_per_frame = 32 * g.max_probes_per_frame;
                        changed = true;
                    }
                    slider!(ui, g.multi_bounce_count, 1..=2, "Rimbalzi");
                    slider!(ui, g.hysteresis, 0.0..=0.97, "Isteresi");
                    slider!(ui, g.normal_bias, 0.0..=1.0, "Bias normale");
                    slider!(ui, g.view_bias, 0.0..=1.0, "Bias vista");
                    if ui.add_enabled(g.authored_volumes.len()<5, egui::Button::new("Aggiungi volume alla camera")).clicked() {
                        g.authored_volumes.push(AuthoredGiVolume::from_preset(
                            format!("Volume {}",g.authored_volumes.len()+1),GiVolumePresetKind::Apartment,eye));
                        changed = true;
                    }
                    let mut remove = None;
                    for (i,vol) in g.authored_volumes.iter_mut().enumerate() {
                        ui.push_id(i, |ui| {
                            toggle!(ui, vol.enabled, &vol.name);
                            for (label,values,min) in [("Centro",&mut vol.center,-100000.0),("Semidimensioni",&mut vol.half_extents,0.05)] {
                                ui.label(label);
                                ui.horizontal(|ui| {
                                    for value in values {
                                        changed |= ui.add(egui::DragValue::new(value).speed(0.1).range(min..=100000.0)).changed();
                                    }
                                });
                            }
                            slider!(ui, vol.blend_distance_m, 0.0..=10.0, "Transizione (m)");
                            if ui.button("Rimuovi volume").clicked() { remove=Some(i); }
                        });
                    }
                    if let Some(i)=remove { g.authored_volumes.remove(i); changed=true; }
                });
                self.changed |= changed;
                ui.horizontal(|ui| {
                    if ui.button("Salva profilo").clicked() { *status=self.save().unwrap_or_else(|e|e); }
                    if ui.button("Carica profilo").clicked() { *status=self.load().unwrap_or_else(|e|e); }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn studio_transport_roundtrip_and_renderer_settings() {
        let mut t = Transport::default();
        t.preset(192, 32, 6, false);
        t.gi.relocation_enabled = false;
        t.camera.iso = 400.0;
        t.physical = true;
        t.denoise = false;
        t.gi.authored_volumes.push(AuthoredGiVolume::from_preset(
            "Test",
            GiVolumePresetKind::Apartment,
            Vec3::X,
        ));
        let copy = Transport::decode(&serde_json::to_vec(&t).unwrap()).unwrap();
        let mut s = RenderSettings::default();
        copy.apply(&mut s);
        assert_eq!(s.dragon_gi.max_probe_rays_per_frame, 6144);
        assert!(!s.dragon_gi.relocation_enabled && !s.rtx_temporal_denoise);
        assert_eq!(s.dragon_gi.authored_volumes[0].center, [1.0, 0.0, 0.0]);
        assert!(s.use_physical_camera && s.physical_camera.iso == 400.0);
        assert_eq!(copy.di.mode, RestirDiMode::Restir);
        t.camera.shutter_speed_s = 0.0;
        assert!(Transport::decode(&serde_json::to_vec(&t).unwrap()).is_err());
    }
}
