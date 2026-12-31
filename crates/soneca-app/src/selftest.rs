//! Scripted run of the real window: keyboard events go through egui to the
//! shell, the window is resized, a frame is read back from the GPU and idle
//! repaints are counted. Writes `report.txt` and `frame.bmp`, then closes.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, ColorImage, Event, Key, Modifiers, ScreenshotCallback, ViewportCommand, vec2,
};
use soneca_terminal_core::{Color, Session, SessionStatus};

const LIMIT: Duration = Duration::from_secs(60);
const IDLE: Duration = Duration::from_secs(5);

#[derive(Clone, Default)]
pub struct Verdict(Arc<AtomicBool>);

impl Verdict {
    pub fn passed(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

enum Step {
    Prompt,
    Output,
    Resized { before: usize },
    Width { cols: usize },
    Screenshot(Arc<Mutex<Option<Arc<ColorImage>>>>),
    Settle(Instant),
    Idle { since: Instant, frames: u32 },
    Exit,
    Done,
}

pub struct SelfTest {
    /// Synthetic events for the next frame.
    pub input: Vec<Event>,
    dir: PathBuf,
    verdict: Verdict,
    report: Vec<String>,
    step: Step,
    started: Instant,
    frames: u32,
}

impl SelfTest {
    pub fn new(cc: &eframe::CreationContext<'_>, dir: PathBuf, verdict: Verdict) -> Self {
        let adapter = cc.wgpu_render_state.as_ref().map(|state| {
            let info = state.adapter.get_info();
            format!(
                "wgpu adapter: {} ({:?}, {:?})",
                info.name, info.backend, info.device_type
            )
        });
        Self {
            input: Vec::new(),
            dir,
            verdict,
            report: vec![adapter.unwrap_or_else(|| "wgpu adapter: none".into())],
            step: Step::Prompt,
            started: Instant::now(),
            frames: 0,
        }
    }

    fn type_line(&mut self, line: &str) {
        self.input.push(Event::Text(line.into()));
        self.input.push(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
    }

    fn pass(&mut self, message: impl Into<String>) {
        self.report.push(format!("ok   {}", message.into()));
    }

    fn finish(&mut self, context: &egui::Context, failure: Option<String>) {
        let passed = failure.is_none();
        match failure {
            Some(failure) => self.report.push(format!("FAIL {failure}")),
            None => self.report.push("PASS".into()),
        }
        let written = fs::create_dir_all(&self.dir)
            .and_then(|()| fs::write(self.dir.join("report.txt"), self.report.join("\n") + "\n"));
        self.verdict
            .0
            .store(passed && written.is_ok(), Ordering::SeqCst);
        self.step = Step::Done;
        context.send_viewport_cmd(ViewportCommand::Close);
    }

    pub fn step(&mut self, context: &egui::Context, session: Option<&Session>) {
        self.frames += 1;
        if matches!(self.step, Step::Done) {
            return;
        }
        let Some(session) = session else {
            return self.finish(context, Some("session did not start".into()));
        };
        let snapshot = session.snapshot();
        if self.started.elapsed() > LIMIT {
            let screen = snapshot.text();
            return self.finish(context, Some(format!("timeout; screen:\n{screen}")));
        }
        let has_line = |wanted: &str| (0..snapshot.rows).any(|r| snapshot.row_text(r) == wanted);

        match &self.step {
            Step::Prompt if snapshot.text().contains("PS ") => {
                self.pass("shell prompt rendered from ConPTY");
                self.type_line("Write-Host -ForegroundColor Green ('soneca-' + 'ok')");
                self.step = Step::Output;
            }
            Step::Output if has_line("soneca-ok") => {
                let green = (0..snapshot.rows)
                    .find(|&r| snapshot.row_text(r) == "soneca-ok")
                    .map(|r| snapshot.row(r)[0].fg);
                if green != Some(Color::Indexed(10)) {
                    let message = format!("expected bright green, got {green:?}");
                    return self.finish(context, Some(message));
                }
                self.pass("egui key events reached the shell; coloured output parsed");
                let before = snapshot.cols;
                context.send_viewport_cmd(ViewportCommand::InnerSize(vec2(760.0, 460.0)));
                self.step = Step::Resized { before };
            }
            Step::Resized { before } if snapshot.cols != *before => {
                let cols = snapshot.cols;
                self.pass(format!(
                    "window resize changed the grid: {before} -> {cols} columns"
                ));
                self.type_line("'largura=' + [Console]::WindowWidth");
                self.step = Step::Width { cols };
            }
            Step::Width { cols } if has_line(&format!("largura={cols}")) => {
                self.pass(format!("shell reports the same width: {cols}"));
                let slot = Arc::new(Mutex::new(None));
                let (sink, repaint) = (Arc::clone(&slot), context.clone());
                context.send_viewport_cmd(ViewportCommand::Screenshot(ScreenshotCallback::new(
                    move |image| {
                        if let Ok(mut slot) = sink.lock() {
                            *slot = Some(image);
                        }
                        repaint.request_repaint();
                    },
                )));
                self.step = Step::Screenshot(slot);
            }
            Step::Screenshot(slot) => {
                let image = slot.lock().ok().and_then(|mut slot| slot.take());
                if let Some(image) = image {
                    let path = self.dir.join("frame.bmp");
                    let bright = image
                        .pixels()
                        .iter()
                        .filter(|p| p.r() > 170 && p.g() > 170)
                        .count();
                    if let Err(error) =
                        fs::create_dir_all(&self.dir).and_then(|()| write_bmp(&path, &image))
                    {
                        return self.finish(context, Some(format!("screenshot: {error}")));
                    }
                    if bright < 100 {
                        return self.finish(context, Some("frame has no visible text".into()));
                    }
                    let [w, h] = image.resolution();
                    self.pass(format!(
                        "GPU frame read back: {w}x{h}, {bright} light pixels"
                    ));
                    self.step = Step::Settle(Instant::now());
                }
            }
            Step::Settle(since) if since.elapsed() > Duration::from_secs(1) => {
                context.request_repaint_after(IDLE);
                self.step = Step::Idle {
                    since: Instant::now(),
                    frames: self.frames,
                };
                return;
            }
            Step::Idle { since, frames } => {
                if since.elapsed() < IDLE {
                    // Timers may fire early; schedule only the remainder.
                    context.request_repaint_after(IDLE - since.elapsed());
                    return;
                }
                // The scheduled wake-up itself is one of these frames.
                let extra = self.frames - frames;
                let seconds = since.elapsed().as_secs_f32();
                if extra > 3 {
                    let message = format!("{extra} frames in {seconds:.1}s of idle");
                    return self.finish(context, Some(message));
                }
                self.pass(format!("idle: {extra} frame(s) in {seconds:.1}s"));
                self.type_line("exit 0");
                self.step = Step::Exit;
            }
            Step::Exit if session.status() == (SessionStatus::Exited { code: Some(0) }) => {
                self.pass("shell exit code 0 reported");
                return self.finish(context, None);
            }
            _ => {}
        }
        // Keep the script moving even when nothing else asks for a frame.
        context.request_repaint_after(Duration::from_millis(100));
    }
}

/// Uncompressed 32-bit BMP, enough to inspect the frame without extra crates.
fn write_bmp(path: &Path, image: &ColorImage) -> std::io::Result<()> {
    let [width, height] = image.resolution();
    let data = (width * height * 4) as u32;
    let mut out = std::io::BufWriter::new(fs::File::create(path)?);
    out.write_all(b"BM")?;
    for value in [54 + data, 0, 54, 40, width as u32] {
        out.write_all(&value.to_le_bytes())?;
    }
    // Negative height: rows are stored top-down.
    out.write_all(&(-(height as i32)).to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&32u16.to_le_bytes())?;
    for value in [0, data, 2835, 2835, 0, 0] {
        out.write_all(&u32::to_le_bytes(value))?;
    }
    for pixel in image.pixels() {
        out.write_all(&[pixel.b(), pixel.g(), pixel.r(), 255])?;
    }
    out.flush()
}
