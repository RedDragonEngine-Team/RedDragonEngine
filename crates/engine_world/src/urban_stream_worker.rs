//! Background tile reads and geometry preparation. The editor installs a finished
//! district together with its collision meshes on the simulation thread.
use crate::urban_tile_importer::{CityStreamingManager, ImportedUrbanDistrict};
use anyhow::Result;
use glam::Vec2;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

#[derive(Debug)]
struct Request {
    generation: u64,
    center: Vec2,
}

struct Completed {
    request: Request,
    tiles: usize,
    district: Result<ImportedUrbanDistrict>,
}

pub struct UrbanStreamWorker {
    requests: mpsc::Sender<Request>,
    results: mpsc::Receiver<Completed>,
    generation: Arc<AtomicU64>,
    pending: Option<Vec2>,
    previous_viewer: Option<Vec2>,
    retry_after: Option<Instant>,
}

impl UrbanStreamWorker {
    pub(crate) fn new(mut source: CityStreamingManager) -> std::io::Result<Self> {
        let (requests, next) = mpsc::channel::<Request>();
        let (ready, results) = mpsc::channel();
        let generation = Arc::new(AtomicU64::new(0));
        let current = Arc::clone(&generation);
        std::thread::Builder::new()
            .name("urban-stream".into())
            .spawn(move || {
                while let Ok(mut request) = next.recv() {
                    for newer in next.try_iter() {
                        request = newer;
                    }
                    let cancelled = || current.load(Ordering::Acquire) != request.generation;
                    let district = source.prepare_district(request.center.to_array(), &cancelled);
                    if cancelled() {
                        continue;
                    }
                    if ready
                        .send(Completed {
                            request,
                            tiles: source.active_tiles_loaded,
                            district,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            requests,
            results,
            generation,
            pending: None,
            previous_viewer: None,
            retry_after: None,
        })
    }

    pub fn tick(
        &mut self,
        active: &mut CityStreamingManager,
        viewer: [f32; 2],
        dt: f32,
        hysteresis: f32,
    ) -> Result<Option<ImportedUrbanDistrict>> {
        let position = Vec2::from_array(viewer);
        let previous = self.previous_viewer.replace(position).unwrap_or(position);
        let movement = position - previous;
        // A teleport has no usable velocity estimate. For regular movement, begin
        // preparing at most half a refresh distance ahead of the viewer.
        let lead = if dt > 0.0 && dt < 1.0 && movement.length() < hysteresis {
            (movement / dt * 0.5).clamp_length_max(hysteresis * 0.5)
        } else {
            Vec2::ZERO
        };
        let target = position + lead;
        let needs_update = active.needs_stream_update(target.to_array(), hysteresis);
        if !needs_update && self.pending.is_some() {
            self.generation.fetch_add(1, Ordering::AcqRel);
            self.pending = None;
        } else if needs_update
            && self
                .pending
                .is_none_or(|center| center.distance(target) >= hysteresis)
            && self.retry_after.is_none_or(|time| Instant::now() >= time)
        {
            let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
            self.requests.send(Request {
                generation,
                center: target,
            })?;
            self.pending = Some(target);
        }
        loop {
            let done = match self.results.try_recv() {
                Ok(done) => done,
                Err(mpsc::TryRecvError::Empty) => return Ok(None),
                Err(mpsc::TryRecvError::Disconnected) => {
                    anyhow::bail!("Urban tile worker disconnected")
                }
            };
            if done.request.generation != self.generation.load(Ordering::Acquire) {
                continue;
            }
            self.pending = None;
            match done.district {
                Ok(district) => {
                    active.last_stream_local_xz = done.request.center.to_array();
                    active.active_tiles_loaded = done.tiles;
                    active.active_buildings_loaded = district.building_count;
                    self.retry_after = None;
                    return Ok(Some(district));
                }
                Err(error) => {
                    self.retry_after = Some(Instant::now() + Duration::from_secs(2));
                    return Err(error);
                }
            }
        }
    }
}

impl Drop for UrbanStreamWorker {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }
}
