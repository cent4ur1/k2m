//! Correlated, bounded screenshot capture. This module knows nothing about
//! window creation: the app reports the viewport it actually rendered, and the
//! callback can only deliver pixels for the one outstanding request.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{ColorImage, ViewportId};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};

use super::page::Page;
use crate::state::overlay_viewport_id;

pub(crate) const SHOT_TIMEOUT: Duration = Duration::from_secs(35);
pub(crate) const BATCH_TIMEOUT: Duration = Duration::from_secs(180);
pub(crate) const SETTLE_TIME: Duration = Duration::from_millis(300);
const MIN_OBSERVATIONS: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OverlayShot {
    pub(crate) file: &'static str,
    pub(crate) column: Option<u8>,
    pub(crate) row: Option<u8>,
    pub(crate) subcell: Option<(u8, u8)>,
    pub(crate) opacity: f32,
}

pub(crate) const OVERLAY_SHOTS: [OverlayShot; 6] = [
    OverlayShot {
        file: "overlay-empty.png",
        column: None,
        row: None,
        subcell: None,
        opacity: 0.88,
    },
    OverlayShot {
        file: "overlay-column.png",
        column: Some(2),
        row: None,
        subcell: None,
        opacity: 0.88,
    },
    OverlayShot {
        file: "overlay-subgrid.png",
        column: Some(2),
        row: Some(2),
        subcell: None,
        opacity: 0.88,
    },
    OverlayShot {
        file: "overlay-highlighted.png",
        column: Some(2),
        row: Some(2),
        subcell: Some((4, 1)),
        opacity: 0.88,
    },
    OverlayShot {
        file: "overlay-min-opacity.png",
        column: Some(2),
        row: Some(2),
        subcell: Some((4, 1)),
        opacity: 0.10,
    },
    OverlayShot {
        file: "overlay-max-opacity.png",
        column: Some(2),
        row: Some(2),
        subcell: Some((4, 1)),
        opacity: 0.96,
    },
];

#[derive(Clone, Debug)]
pub(crate) enum ShotTarget {
    Settings(Page),
    Overlay(OverlayShot),
}

#[derive(Clone, Debug)]
pub(crate) struct ShotSpec {
    pub(crate) path: PathBuf,
    pub(crate) target: ShotTarget,
}

impl ShotSpec {
    pub(crate) fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}

/// The actual rendered native viewport, sampled in that viewport's UI pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ViewSignature {
    pub(crate) viewport: ViewportId,
    logical: [u32; 2],
    pixels_per_point: u32,
    pub(crate) pixels: [u32; 2],
}

impl ViewSignature {
    /// Returns `None` until the platform supplies a finite logical rect and
    /// native scale factor. The readback is in physical pixels and must agree
    /// with these dimensions, not with the requested settings-window size.
    pub(crate) fn new(
        viewport: ViewportId,
        logical: [f32; 2],
        pixels_per_point: f32,
    ) -> Option<Self> {
        if !logical.iter().all(|n| n.is_finite() && *n > 0.0)
            || !pixels_per_point.is_finite()
            || pixels_per_point <= 0.0
        {
            return None;
        }
        let pixels = [
            (logical[0] * pixels_per_point).round(),
            (logical[1] * pixels_per_point).round(),
        ];
        if pixels.iter().any(|n| *n < 1.0 || *n > u32::MAX as f32) {
            return None;
        }
        Some(Self {
            viewport,
            logical: logical.map(f32::to_bits),
            pixels_per_point: pixels_per_point.to_bits(),
            pixels: pixels.map(|n| n as u32),
        })
    }
}

#[derive(Clone, Debug)]
pub(crate) struct CaptureTicket {
    token: u64,
    viewport: ViewportId,
    pixels: [u32; 2],
}

impl CaptureTicket {
    pub(crate) fn token(&self) -> u64 {
        self.token
    }

    pub(crate) fn viewport(&self) -> ViewportId {
        self.viewport
    }

    #[cfg(test)]
    pub(crate) fn pixels(&self) -> [u32; 2] {
        self.pixels
    }
}

#[derive(Debug)]
pub(crate) struct DeliveredFrame {
    pub(crate) token: u64,
    pub(crate) image: ColorImage,
    pub(crate) path: PathBuf,
    pub(crate) expected_pixels: [u32; 2],
}

#[derive(Debug)]
pub(crate) enum DriverAction {
    None,
    Begin(ShotSpec),
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PixelAcceptance {
    Accepted,
    Stale,
    ProtocolError,
}

#[derive(Debug)]
struct Observation {
    signature: ViewSignature,
    since: Instant,
    count: u32,
}

#[derive(Debug)]
struct Pending {
    ticket: CaptureTicket,
    path: PathBuf,
}

#[derive(Debug)]
enum Stage {
    Begin,
    Observe {
        viewport: ViewportId,
        observation: Option<Observation>,
    },
    Await(Pending),
    Saving(Pending),
    Closed,
}

/// One batch, owned by the main UI thread apart from its short-lived callback
/// handoff. All state transitions are explicit; elapsed time alone never
/// advances a shot or produces a success outcome.
#[derive(Debug)]
pub(crate) struct CaptureState {
    specs: Vec<ShotSpec>,
    index: usize,
    stage: Stage,
    started: Instant,
    step_started: Instant,
    next_token: u64,
    delivery: Option<ColorImage>,
    restore_opacity: f32,
    outcome: Option<Result<(), String>>,
    close_sent: bool,
    shot_timeout: Duration,
    batch_timeout: Duration,
    settle_time: Duration,
}

impl CaptureState {
    pub(crate) fn new(dir: &Path, restore_opacity: f32) -> Self {
        let mut specs: Vec<ShotSpec> = Page::ALL
            .iter()
            .map(|page| ShotSpec {
                path: dir.join(format!("settings-{}.png", page.slug())),
                target: ShotTarget::Settings(*page),
            })
            .collect();
        specs.extend(OVERLAY_SHOTS.iter().map(|shot| ShotSpec {
            path: dir.join(shot.file),
            target: ShotTarget::Overlay(*shot),
        }));
        let now = Instant::now();
        Self {
            specs,
            index: 0,
            stage: Stage::Begin,
            started: now,
            step_started: now,
            next_token: 1,
            delivery: None,
            restore_opacity,
            outcome: None,
            close_sent: false,
            shot_timeout: SHOT_TIMEOUT,
            batch_timeout: BATCH_TIMEOUT,
            settle_time: SETTLE_TIME,
        }
    }

    pub(crate) fn restore_opacity(&self) -> f32 {
        self.restore_opacity
    }

    #[cfg(test)]
    pub(crate) fn current_spec(&self) -> Option<&ShotSpec> {
        self.specs.get(self.index)
    }

    pub(crate) fn pending_viewport(&self) -> Option<ViewportId> {
        match &self.stage {
            Stage::Observe { viewport, .. } => Some(*viewport),
            Stage::Await(pending) | Stage::Saving(pending) => Some(pending.ticket.viewport),
            Stage::Begin | Stage::Closed => None,
        }
    }

    pub(crate) fn outcome(&self) -> Option<&Result<(), String>> {
        self.outcome.as_ref()
    }

    /// Record an outcome only once. A later shutdown/cancellation must not
    /// replace the verified success or the first failure that caused cleanup.
    pub(crate) fn cancel_if_running(&mut self) {
        if self.outcome.is_none() {
            let completed = self.index;
            let total = self.specs.len();
            self.finish(Err(format!(
                "Screenshot batch was cancelled before completion ({completed}/{total} shots accepted)."
            )));
        }
    }

    fn finish(&mut self, outcome: Result<(), String>) {
        if self.outcome.is_none() {
            self.outcome = Some(outcome);
        }
        self.stage = Stage::Closed;
        self.delivery = None;
    }

    fn fail(&mut self, message: impl Into<String>) {
        let mut message = message.into();
        if let Some(spec) = self.specs.get(self.index) {
            message.push_str(&format!(
                " [shot {}/{}: {}]",
                self.index + 1,
                self.specs.len(),
                spec.name()
            ));
        }
        self.finish(Err(message));
    }

    pub(crate) fn poll(&mut self, now: Instant) -> DriverAction {
        if self.outcome.is_some() {
            if !self.close_sent {
                self.close_sent = true;
                return DriverAction::Close;
            }
            return DriverAction::None;
        }
        if now.saturating_duration_since(self.started) >= self.batch_timeout {
            let completed = self.index;
            let total = self.specs.len();
            self.fail(format!(
                "Screenshot batch exceeded its {:?} limit after {completed}/{total} shots saved with matching RGBA readback",
                self.batch_timeout
            ));
            return self.poll(now);
        }
        if !matches!(self.stage, Stage::Begin)
            && now.saturating_duration_since(self.step_started) >= self.shot_timeout
        {
            let detail = match &self.stage {
                Stage::Observe { .. } => {
                    "the target viewport never supplied a stable rendered frame"
                }
                Stage::Await(_) => "the matching viewport screenshot callback did not arrive",
                Stage::Saving(_) => "the received screenshot could not be validated",
                Stage::Begin | Stage::Closed => "the shot did not complete",
            };
            self.fail(format!(
                "Screenshot timed out after {:?}: {detail}",
                self.shot_timeout
            ));
            return self.poll(now);
        }
        if self.index >= self.specs.len() {
            self.finish(Ok(()));
            return self.poll(now);
        }
        if matches!(self.stage, Stage::Begin) {
            if now < self.step_started {
                return DriverAction::None;
            }
            let spec = self.specs[self.index].clone();
            let viewport = match &spec.target {
                ShotTarget::Settings(_) => ViewportId::ROOT,
                ShotTarget::Overlay(_) => overlay_viewport_id(),
            };
            self.stage = Stage::Observe {
                viewport,
                observation: None,
            };
            self.step_started = now;
            return DriverAction::Begin(spec);
        }
        DriverAction::None
    }

    /// Called only from the UI pass belonging to `signature.viewport`. A
    /// signature change restarts settling; a timeout cannot substitute for it.
    pub(crate) fn observe(
        &mut self,
        signature: Option<ViewSignature>,
        now: Instant,
    ) -> Option<CaptureTicket> {
        if self.outcome.is_some() {
            return None;
        }
        if now.saturating_duration_since(self.started) >= self.batch_timeout {
            let completed = self.index;
            let total = self.specs.len();
            self.fail(format!(
                "Screenshot batch exceeded its {:?} limit after {completed}/{total} shots saved with matching RGBA readback",
                self.batch_timeout
            ));
            return None;
        }
        if now.saturating_duration_since(self.step_started) >= self.shot_timeout {
            let detail = match &self.stage {
                Stage::Observe { .. } => {
                    "the target viewport never supplied a stable rendered frame"
                }
                Stage::Await(_) => "the matching viewport screenshot callback did not arrive",
                Stage::Saving(_) => "the received screenshot could not be validated",
                Stage::Begin | Stage::Closed => "the shot did not complete",
            };
            self.fail(format!(
                "Screenshot timed out after {:?}: {detail}",
                self.shot_timeout
            ));
            return None;
        }
        let Stage::Observe {
            viewport,
            observation,
        } = &mut self.stage
        else {
            return None;
        };
        let Some(signature) = signature else {
            *observation = None;
            return None;
        };
        if signature.viewport != *viewport {
            return None;
        }
        let settled = match observation {
            Some(seen) if seen.signature == signature => {
                seen.count = seen.count.saturating_add(1);
                seen.count >= MIN_OBSERVATIONS
                    && now.saturating_duration_since(seen.since) >= self.settle_time
            }
            _ => {
                *observation = Some(Observation {
                    signature,
                    since: now,
                    count: 1,
                });
                false
            }
        };
        if !settled {
            return None;
        }
        let token = self.next_token;
        self.next_token = self.next_token.saturating_add(1);
        let ticket = CaptureTicket {
            token,
            viewport: signature.viewport,
            pixels: signature.pixels,
        };
        let path = self.specs[self.index].path.clone();
        self.stage = Stage::Await(Pending {
            ticket: ticket.clone(),
            path,
        });
        Some(ticket)
    }

    /// Callback-side handoff. It never touches egui or the filesystem and the
    /// caller releases the lock before waking the root viewport.
    pub(crate) fn accept_pixels(&mut self, token: u64, image: &ColorImage) -> PixelAcceptance {
        if self.outcome.is_some() {
            return PixelAcceptance::Stale;
        }
        let Stage::Await(pending) = &self.stage else {
            self.fail(format!(
                "Unexpected screenshot callback for token {token} outside an outstanding request"
            ));
            return PixelAcceptance::ProtocolError;
        };
        if pending.ticket.token != token || self.delivery.is_some() {
            self.fail(format!(
                "Unexpected or duplicate screenshot callback for token {token}; expected {}",
                pending.ticket.token
            ));
            return PixelAcceptance::ProtocolError;
        }
        self.delivery = Some(image.clone());
        PixelAcceptance::Accepted
    }

    /// Takes the raw image out for PNG encoding/validation without holding the
    /// capture lock during I/O. Only a request awaiting delivery can do this.
    pub(crate) fn take_delivery(&mut self) -> Option<DeliveredFrame> {
        if !matches!(self.stage, Stage::Await(_)) {
            return None;
        }
        let image = self.delivery.take()?;
        let pending = match std::mem::replace(&mut self.stage, Stage::Closed) {
            Stage::Await(pending) => pending,
            _ => unreachable!(),
        };
        let delivery = DeliveredFrame {
            token: pending.ticket.token,
            image,
            path: pending.path.clone(),
            expected_pixels: pending.ticket.pixels,
        };
        self.stage = Stage::Saving(pending);
        Some(delivery)
    }

    pub(crate) fn complete_delivery(
        &mut self,
        token: u64,
        result: Result<(), String>,
        now: Instant,
    ) {
        if self.outcome.is_some() {
            return;
        }
        let valid = matches!(
            &self.stage,
            Stage::Saving(pending) if pending.ticket.token == token
        );
        if !valid {
            self.fail(format!(
                "Screenshot result for token {token} did not match the request being encoded"
            ));
            return;
        }
        match result {
            Ok(()) => {
                log::info!(
                    "K2M screenshot saved; RGBA readback matches ({}/{}): {}",
                    self.index + 1,
                    self.specs.len(),
                    self.specs[self.index].path.display()
                );
                self.index += 1;
                if self.index >= self.specs.len() {
                    self.finish(Ok(()));
                } else {
                    self.stage = Stage::Begin;
                    self.step_started = now;
                }
            }
            Err(err) => self.fail(err),
        }
    }
}

/// Refuse to reuse any output name. A failed run may leave a partial batch, but
/// a later run can never mistake or overwrite a previous image.
pub(crate) fn prepare_directory(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|err| {
        format!(
            "Could not create screenshot directory {}: {err}",
            dir.display()
        )
    })?;
    let state = CaptureState::new(dir, 0.0);
    for spec in &state.specs {
        match spec.path.symlink_metadata() {
            Ok(_) => {
                return Err(format!(
                    "Refusing to overwrite existing output {}. Use a fresh directory.",
                    spec.path.display()
                ));
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(format!(
                    "Could not inspect screenshot output {}: {err}",
                    spec.path.display()
                ));
            }
        }
    }
    Ok(())
}

/// Encode, then decode and compare every RGBA byte with the viewport readback.
/// This proves a readable lossless copy of the callback, not that it depicts
/// the requested page or state; UI passes and captured images still need review.
pub(crate) fn save_verified_png(
    path: &Path,
    image: &ColorImage,
    expected: [u32; 2],
) -> Result<(), String> {
    let [w, h] = image.resolution();
    let actual = [w as u32, h as u32];
    if w == 0 || h == 0 || actual != expected {
        return Err(format!(
            "Screenshot dimensions {w}×{h} do not match the rendered viewport {}×{}",
            expected[0], expected[1]
        ));
    }
    if image.as_raw().len() != w.saturating_mul(h).saturating_mul(4) {
        return Err(format!(
            "Screenshot RGBA byte count does not match {w}×{h} readback"
        ));
    }
    let mut encoded = Cursor::new(Vec::new());
    image::write_buffer_with_format(
        &mut encoded,
        image.as_raw(),
        actual[0],
        actual[1],
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .map_err(|err| format!("Could not encode {}: {err}", path.display()))?;
    let verify = |encoded: &[u8]| -> Result<(), String> {
        let decoded = image::load_from_memory(encoded)
            .map_err(|err| format!("Could not decode {}: {err}", path.display()))?
            .into_rgba8();
        if decoded.dimensions() != (actual[0], actual[1]) {
            return Err(format!(
                "Decoded PNG dimensions {}×{} do not match readback {w}×{h}",
                decoded.width(),
                decoded.height()
            ));
        }
        if decoded.as_raw().as_slice() != image.as_raw() {
            return Err(format!(
                "Decoded PNG pixels differ from the {} viewport readback",
                path.display()
            ));
        }
        Ok(())
    };
    verify(encoded.get_ref())?;
    // Never truncate or replace a name someone else already claimed. This
    // create-new operation is the ownership boundary for failure cleanup.
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|err| {
            if err.kind() == std::io::ErrorKind::AlreadyExists {
                format!("Refusing to overwrite existing output {}", path.display())
            } else {
                format!("Could not create {}: {err}", path.display())
            }
        })?;
    let written = (|| -> Result<Vec<u8>, String> {
        file.write_all(encoded.get_ref())
            .and_then(|()| file.flush())
            .map_err(|err| format!("Could not write {}: {err}", path.display()))?;
        let mut readback = Vec::new();
        file.seek(SeekFrom::Start(0))
            .and_then(|_| file.read_to_end(&mut readback))
            .map_err(|err| format!("Could not reopen {}: {err}", path.display()))?;
        Ok(readback)
    })();
    drop(file);
    let check = written.and_then(|readback| verify(&readback));
    if check.is_err() {
        // Only reached after create_new succeeded for this invocation.
        let _ = std::fs::remove_file(path);
    }
    check
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT_PATH: AtomicU32 = AtomicU32::new(0);

    fn test_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "k2m-capture-unit-{}-{}-{label}",
            std::process::id(),
            NEXT_PATH.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn image(pixels: [u32; 2]) -> ColorImage {
        ColorImage::filled(
            [pixels[0] as usize, pixels[1] as usize],
            egui::Color32::from_rgba_premultiplied(17, 29, 43, 200),
        )
    }

    fn fixture() -> CaptureState {
        let mut state = CaptureState::new(Path::new("synthetic-unused-directory"), 0.73);
        state.specs.truncate(2);
        state
    }

    fn signature(viewport: ViewportId, logical: [f32; 2], ppp: f32) -> ViewSignature {
        ViewSignature::new(viewport, logical, ppp).unwrap()
    }

    fn begin(state: &mut CaptureState, now: Instant) -> ViewSignature {
        let DriverAction::Begin(spec) = state.poll(now) else {
            panic!("expected Begin")
        };
        let viewport = match spec.target {
            ShotTarget::Settings(_) => ViewportId::ROOT,
            ShotTarget::Overlay(_) => overlay_viewport_id(),
        };
        assert!(matches!(state.stage, Stage::Observe { viewport: v, .. } if v == viewport));
        signature(viewport, [700.0, 900.0], 2.0)
    }

    fn ticket(state: &mut CaptureState, signature: ViewSignature, at: Instant) -> CaptureTicket {
        assert!(state.observe(Some(signature), at).is_none());
        let ticket = state
            .observe(Some(signature), at + SETTLE_TIME)
            .expect("stable target should request a screenshot");
        assert!(state.observe(Some(signature), at + SETTLE_TIME).is_none());
        ticket
    }

    fn deliver_and_complete(state: &mut CaptureState, ticket: &CaptureTicket, now: Instant) {
        assert_eq!(
            state.accept_pixels(ticket.token, &image(ticket.pixels)),
            PixelAcceptance::Accepted
        );
        let frame = state.take_delivery().expect("pixel handoff");
        assert_eq!(frame.token, ticket.token);
        assert_eq!(frame.expected_pixels, ticket.pixels);
        state.complete_delivery(frame.token, Ok(()), now);
    }

    #[test]
    fn stable_rendered_observations_not_elapsed_time_issue_one_ticket() {
        let mut state = fixture();
        let start = state.started;
        let sig = begin(&mut state, start);
        assert!(state.observe(None, start).is_none());
        assert!(state.observe(Some(sig), start).is_none());
        assert!(state.observe(Some(sig), start + SETTLE_TIME / 2).is_none());
        assert_eq!(state.index, 0);
        assert!(matches!(
            state.poll(start + SETTLE_TIME),
            DriverAction::None
        ));
        let ticket = state.observe(Some(sig), start + SETTLE_TIME).unwrap();
        assert!(state.observe(Some(sig), start + SETTLE_TIME * 2).is_none());
        assert_eq!(ticket.token, 1);
        assert_eq!(ticket.pixels(), [1400, 1800]);
    }

    #[test]
    fn invalid_geometry_and_scale_changes_reset_settling_and_other_viewports_are_ignored() {
        for ppp in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
            assert!(ViewSignature::new(ViewportId::ROOT, [700.0, 900.0], ppp).is_none());
        }
        for logical in [
            [f32::NAN, 1.0],
            [1.0, f32::INFINITY],
            [0.0, 9.0],
            [-1.0, 9.0],
            [1e30, 1.0],
        ] {
            assert!(ViewSignature::new(ViewportId::ROOT, logical, 1.0).is_none());
        }
        let mut state = fixture();
        let start = state.started;
        let sig = begin(&mut state, start);
        assert!(state.observe(Some(sig), start).is_none());
        let other = signature(overlay_viewport_id(), [10.0, 20.0], 1.0);
        assert!(
            state
                .observe(Some(other), start + SETTLE_TIME / 2)
                .is_none()
        );
        assert!(
            matches!(&state.stage, Stage::Observe { observation: Some(seen), .. } if seen.count == 1)
        );
        assert!(state.observe(None, start + SETTLE_TIME).is_none());
        assert!(matches!(
            &state.stage,
            Stage::Observe {
                observation: None,
                ..
            }
        ));
        assert!(state.observe(Some(sig), start + SETTLE_TIME * 2).is_none());
        let changed = signature(ViewportId::ROOT, [701.0, 900.0], 2.0);
        assert!(
            state
                .observe(Some(changed), start + SETTLE_TIME * 3)
                .is_none()
        );
        assert!(
            state
                .observe(Some(changed), start + SETTLE_TIME * 4)
                .is_some()
        );
        let mut resized = fixture();
        let at = resized.started;
        let sig = begin(&mut resized, at);
        assert!(resized.observe(Some(sig), at).is_none());
        let scaled = signature(ViewportId::ROOT, [700.0, 900.0], 1.0);
        assert!(resized.observe(Some(scaled), at + SETTLE_TIME).is_none());
        assert!(
            resized
                .observe(Some(scaled), at + SETTLE_TIME * 2)
                .is_some()
        );
    }

    #[test]
    fn wrong_or_duplicate_callbacks_fail_without_accepting_or_overwriting_first_error() {
        let mut state = fixture();
        let start = state.started;
        let sig = begin(&mut state, start);
        let good = ticket(&mut state, sig, start);
        assert_eq!(
            state.accept_pixels(good.token + 1, &image(good.pixels)),
            PixelAcceptance::ProtocolError
        );
        assert!(
            state
                .outcome()
                .unwrap()
                .as_ref()
                .unwrap_err()
                .contains("expected")
        );
        assert!(state.take_delivery().is_none());
        assert_eq!(state.index, 0);
        assert_eq!(
            state.accept_pixels(1, &image([1400, 1800])),
            PixelAcceptance::Stale
        );
        assert!(
            state
                .outcome()
                .unwrap()
                .as_ref()
                .unwrap_err()
                .contains("expected")
        );
        state.cancel_if_running();
        assert!(matches!(state.poll(start), DriverAction::Close));
        assert!(matches!(state.poll(start), DriverAction::None));

        let mut state = fixture();
        let start = state.started;
        let sig = begin(&mut state, start);
        let good = ticket(&mut state, sig, start);
        assert_eq!(
            state.accept_pixels(good.token, &image(good.pixels)),
            PixelAcceptance::Accepted
        );
        assert_eq!(
            state.accept_pixels(good.token, &image(good.pixels)),
            PixelAcceptance::ProtocolError
        );
        assert!(state.outcome().unwrap().is_err());
        assert!(state.take_delivery().is_none());

        let mut state = fixture();
        let start = state.started;
        let first = {
            let sig = begin(&mut state, start);
            ticket(&mut state, sig, start)
        };
        deliver_and_complete(&mut state, &first, start + SETTLE_TIME);
        let at = start + Duration::from_secs(1);
        let sig = begin(&mut state, at);
        let second = ticket(&mut state, sig, at);
        assert_ne!(first.token, second.token);
        assert_eq!(
            state.accept_pixels(first.token, &image(first.pixels)),
            PixelAcceptance::ProtocolError
        );
        assert!(
            state
                .outcome()
                .unwrap()
                .as_ref()
                .unwrap_err()
                .contains("expected")
        );
        assert!(state.take_delivery().is_none());
    }

    #[test]
    fn callbacks_during_encoding_are_rejected_and_result_tokens_must_match() {
        let mut state = fixture();
        let start = state.started;
        let good = {
            let sig = begin(&mut state, start);
            ticket(&mut state, sig, start)
        };
        assert_eq!(
            state.accept_pixels(good.token, &image(good.pixels)),
            PixelAcceptance::Accepted
        );
        let frame = state.take_delivery().unwrap();
        assert_eq!(
            state.accept_pixels(good.token, &image(good.pixels)),
            PixelAcceptance::ProtocolError
        );
        assert!(state.outcome().unwrap().is_err());
        state.complete_delivery(frame.token, Ok(()), start + SETTLE_TIME);
        assert!(state.outcome().unwrap().is_err());
        assert_eq!(state.index, 0);

        let mut state = fixture();
        let start = state.started;
        let good = {
            let sig = begin(&mut state, start);
            ticket(&mut state, sig, start)
        };
        assert_eq!(
            state.accept_pixels(good.token, &image(good.pixels)),
            PixelAcceptance::Accepted
        );
        let frame = state.take_delivery().unwrap();
        state.complete_delivery(frame.token + 1, Ok(()), start + SETTLE_TIME);
        assert!(
            state
                .outcome()
                .unwrap()
                .as_ref()
                .unwrap_err()
                .contains("did not match")
        );
        assert_eq!(state.index, 0);
    }

    #[test]
    fn deadlines_apply_while_observing_awaiting_saving_and_between_shots() {
        let mut state = fixture();
        let start = state.started;
        let _ = begin(&mut state, start);
        assert!(matches!(
            state.poll(start + state.shot_timeout),
            DriverAction::Close
        ));
        assert!(
            state
                .outcome()
                .unwrap()
                .as_ref()
                .unwrap_err()
                .contains("stable rendered frame")
        );

        let mut state = fixture();
        let start = state.started;
        let sig = begin(&mut state, start);
        let _ = ticket(&mut state, sig, start);
        assert!(matches!(
            state.poll(start + state.shot_timeout),
            DriverAction::Close
        ));
        assert!(
            state
                .outcome()
                .unwrap()
                .as_ref()
                .unwrap_err()
                .contains("callback did not arrive")
        );
        assert_eq!(
            state.accept_pixels(1, &image([1400, 1800])),
            PixelAcceptance::Stale
        );

        let mut state = fixture();
        let start = state.started;
        let good = {
            let sig = begin(&mut state, start);
            ticket(&mut state, sig, start)
        };
        assert_eq!(
            state.accept_pixels(good.token, &image(good.pixels)),
            PixelAcceptance::Accepted
        );
        let frame = state.take_delivery().unwrap();
        assert!(matches!(
            state.poll(start + state.shot_timeout),
            DriverAction::Close
        ));
        assert!(
            state
                .outcome()
                .unwrap()
                .as_ref()
                .unwrap_err()
                .contains("could not be validated")
        );
        state.complete_delivery(frame.token, Ok(()), start + state.shot_timeout);
        assert!(state.outcome().unwrap().is_err());

        let mut state = fixture();
        let start = state.started;
        let first = {
            let sig = begin(&mut state, start);
            ticket(&mut state, sig, start)
        };
        let saved_at = start + Duration::from_secs(12);
        deliver_and_complete(&mut state, &first, saved_at);
        assert!(matches!(
            state.poll(saved_at - Duration::from_millis(1)),
            DriverAction::None
        ));
        let DriverAction::Begin(spec) = state.poll(saved_at) else {
            panic!("second shot must begin")
        };
        assert!(matches!(
            state.poll(saved_at + state.shot_timeout - Duration::from_millis(1)),
            DriverAction::None
        ));
        assert!(matches!(
            state.poll(saved_at + state.shot_timeout),
            DriverAction::Close
        ));
        assert_eq!(spec.path, state.specs[1].path);
        assert!(state.current_spec().is_some());
        assert_eq!(state.restore_opacity(), 0.73);
    }

    #[test]
    fn batch_deadline_wins_and_cancellation_preserves_the_first_outcome() {
        let mut state = fixture();
        let start = state.started;
        let sig = begin(&mut state, start);
        assert!(
            state
                .observe(Some(sig), start + state.batch_timeout)
                .is_none()
        );
        assert!(matches!(
            state.poll(start + state.batch_timeout),
            DriverAction::Close
        ));
        assert!(
            state
                .outcome()
                .unwrap()
                .as_ref()
                .unwrap_err()
                .contains("batch exceeded")
        );
        assert_eq!(
            state.accept_pixels(1, &image([1400, 1800])),
            PixelAcceptance::Stale
        );
        state.cancel_if_running();
        assert!(
            state
                .outcome()
                .unwrap()
                .as_ref()
                .unwrap_err()
                .contains("batch exceeded")
        );
    }

    #[test]
    fn encode_failure_ends_batch_cancellation_fails_and_only_complete_success_closes() {
        let mut state = fixture();
        let start = state.started;
        let good = {
            let sig = begin(&mut state, start);
            ticket(&mut state, sig, start)
        };
        assert_eq!(
            state.accept_pixels(good.token, &image(good.pixels)),
            PixelAcceptance::Accepted
        );
        let frame = state.take_delivery().unwrap();
        state.complete_delivery(frame.token, Err("disk full".into()), start + SETTLE_TIME);
        assert!(
            state
                .outcome()
                .unwrap()
                .as_ref()
                .unwrap_err()
                .contains("disk full")
        );
        assert_eq!(state.index, 0);
        assert!(matches!(state.poll(start), DriverAction::Close));
        assert!(matches!(state.poll(start), DriverAction::None));
        state.cancel_if_running();
        assert!(
            state
                .outcome()
                .unwrap()
                .as_ref()
                .unwrap_err()
                .contains("disk full")
        );

        let mut cancelled = fixture();
        let start = cancelled.started;
        let sig = begin(&mut cancelled, start);
        assert!(cancelled.outcome().is_none());
        cancelled.cancel_if_running();
        assert!(cancelled.outcome().unwrap().is_err());
        assert!(
            cancelled
                .observe(Some(sig), start + state.settle_time)
                .is_none()
        );
        assert_eq!(
            cancelled.accept_pixels(1, &image([1, 1])),
            PixelAcceptance::Stale
        );
        assert!(matches!(cancelled.poll(start), DriverAction::Close));

        let mut state = fixture();
        let start = state.started;
        for _ in 0..2 {
            let at = state.step_started;
            let good = {
                let sig = begin(&mut state, at);
                ticket(&mut state, sig, at)
            };
            deliver_and_complete(&mut state, &good, at + SETTLE_TIME);
        }
        assert!(state.outcome().unwrap().is_ok());
        assert_eq!(state.index, 2);
        assert!(state.observe(None, start).is_none());
        assert!(matches!(state.poll(start), DriverAction::Close));
        assert_eq!(
            state.accept_pixels(99, &image([1, 1])),
            PixelAcceptance::Stale
        );
        state.cancel_if_running();
        assert!(state.outcome().unwrap().is_ok());
    }

    #[test]
    fn png_roundtrip_matches_raw_pixels_and_refuses_bad_size_or_existing_output() {
        let dir = test_dir("png");
        prepare_directory(&dir).unwrap();
        let path = dir.join("roundtrip.png");
        let im = image([7, 5]);
        assert!(save_verified_png(&path, &im, [7, 6]).is_err());
        assert!(save_verified_png(&path, &im, [0, 5]).is_err());
        assert!(!path.exists());
        let empty = image([0, 0]);
        assert!(save_verified_png(&path, &empty, [0, 0]).is_err());
        assert!(save_verified_png(&path, &im, [7, u32::MAX]).is_err());
        assert!(!path.exists());
        save_verified_png(&path, &im, [7, 5]).unwrap();
        let decoded = image::ImageReader::open(&path)
            .unwrap()
            .decode()
            .unwrap()
            .into_rgba8();
        assert_eq!(decoded.dimensions(), (7, 5));
        assert_eq!(decoded.as_raw().as_slice(), im.as_raw());
        assert!(save_verified_png(&path, &im, [7, 5]).is_err());
        assert!(!std::fs::read(&path).unwrap().is_empty());
        let decoded_again = image::ImageReader::open(&path)
            .unwrap()
            .decode()
            .unwrap()
            .into_rgba8();
        assert_eq!(decoded_again.as_raw(), decoded.as_raw());
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn preparation_refuses_dangling_output_links_without_deleting_them() {
        let dir = test_dir("symlink");
        std::fs::create_dir_all(&dir).unwrap();
        std::os::unix::fs::symlink(dir.join("does-not-exist"), dir.join("overlay-empty.png"))
            .unwrap();
        assert!(
            prepare_directory(&dir)
                .unwrap_err()
                .contains("Refusing to overwrite")
        );
        assert!(dir.join("overlay-empty.png").symlink_metadata().is_ok());
        assert!(!dir.join("does-not-exist").exists());
        std::fs::remove_file(dir.join("overlay-empty.png")).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn batch_names_are_five_pages_then_six_overlay_states() {
        let state = CaptureState::new(Path::new("synthetic-unused-directory"), 0.5);
        let names: Vec<String> = state.specs.iter().map(ShotSpec::name).collect();
        assert_eq!(
            names[..5],
            [
                "settings-general.png",
                "settings-appearance.png",
                "settings-actions.png",
                "settings-permissions.png",
                "settings-about.png"
            ]
        );
        assert_eq!(
            names[5..],
            [
                "overlay-empty.png",
                "overlay-column.png",
                "overlay-subgrid.png",
                "overlay-highlighted.png",
                "overlay-min-opacity.png",
                "overlay-max-opacity.png"
            ]
        );
        assert_eq!(OVERLAY_SHOTS[4].opacity, 0.10);
        assert_eq!(OVERLAY_SHOTS[5].opacity, 0.96);
    }
}
