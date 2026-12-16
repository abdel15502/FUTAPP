//! Audio playback via rodio. Runs on a dedicated thread; UI polls state.

use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;

use parking_lot::RwLock;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PlayerState {
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone, Serialize)]
pub struct NowPlaying {
    pub path: String,
    pub state: PlayerState,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub volume: f32,
    pub error: Option<String>,
}

enum Cmd {
    Play(PathBuf),
    Pause,
    Resume,
    Stop,
    Seek(f64),
    SetVolume(f32),
    Quit,
}

/// Thread-safe audio player handle.
pub struct AudioPlayer {
    tx: mpsc::Sender<Cmd>,
    state: Arc<RwLock<NowPlaying>>,
}

impl AudioPlayer {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Cmd>();
        let state = Arc::new(RwLock::new(NowPlaying {
            path: String::new(),
            state: PlayerState::Stopped,
            position_secs: 0.0,
            duration_secs: 0.0,
            volume: 1.0,
            error: None,
        }));
        let state2 = state.clone();
        thread::spawn(move || player_thread(rx, state2));
        Self { tx, state }
    }

    pub fn snapshot(&self) -> NowPlaying {
        self.state.read().clone()
    }

    pub fn play(&self, path: PathBuf) {
        let _ = self.tx.send(Cmd::Play(path));
    }
    pub fn pause(&self) {
        let _ = self.tx.send(Cmd::Pause);
    }
    pub fn resume(&self) {
        let _ = self.tx.send(Cmd::Resume);
    }
    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
    pub fn seek(&self, secs: f64) {
        let _ = self.tx.send(Cmd::Seek(secs));
    }
    pub fn set_volume(&self, v: f32) {
        let _ = self.tx.send(Cmd::SetVolume(v.clamp(0.0, 1.0)));
    }
}

impl Default for AudioPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Quit);
    }
}

fn player_thread(rx: mpsc::Receiver<Cmd>, state: Arc<RwLock<NowPlaying>>) {
    use rodio::Source;

    let (stream, handle) = match rodio::OutputStream::try_default() {
        Ok(s) => s,
        Err(e) => {
            state.write().error = Some(format!("audio device: {}", e));
            // Still consume commands so callers don't panic.
            while rx.recv().is_ok() {}
            return;
        }
    };
    let _keep_alive = stream;

    let mut sink: Option<rodio::Sink> = None;
    let mut current: Option<PathBuf> = None;

    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::Play(path) => {
                let file = match std::fs::File::open(&path) {
                    Ok(f) => f,
                    Err(e) => {
                        state.write().error = Some(e.to_string());
                        continue;
                    }
                };
                let source = match rodio::Decoder::new(file) {
                    Ok(s) => s,
                    Err(e) => {
                        state.write().error = Some(format!("unsupported format: {}", e));
                        continue;
                    }
                };
                let total = source
                    .total_duration()
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                let s = match rodio::Sink::try_new(&handle) {
                    Ok(s) => s,
                    Err(e) => {
                        state.write().error = Some(format!("sink: {}", e));
                        continue;
                    }
                };
                s.append(source);
                s.play();
                sink = Some(s);
                current = Some(path.clone());
                let mut st = state.write();
                st.path = path.to_string_lossy().to_string();
                st.state = PlayerState::Playing;
                st.position_secs = 0.0;
                st.duration_secs = total;
                st.error = None;
            }
            Cmd::Pause => {
                if let Some(s) = &sink {
                    s.pause();
                    state.write().state = PlayerState::Paused;
                }
            }
            Cmd::Resume => {
                if let Some(s) = &sink {
                    s.play();
                    state.write().state = PlayerState::Playing;
                }
            }
            Cmd::Stop => {
                sink = None;
                current = None;
                let mut st = state.write();
                st.state = PlayerState::Stopped;
                st.position_secs = 0.0;
                st.path.clear();
            }
            Cmd::Seek(secs) => {
                // rodio 0.17 cannot seek arbitrary positions without a seekable source;
                // we approximate by tracking position for UI and document the limitation.
                let mut st = state.write();
                st.position_secs = secs.clamp(0.0, st.duration_secs.max(secs));
            }
            Cmd::SetVolume(v) => {
                if let Some(s) = &sink {
                    s.set_volume(v);
                }
                state.write().volume = v;
            }
            Cmd::Quit => break,
        }
        // Update position estimate.
        if let (Some(s), Some(_)) = (&sink, &current) {
            // rodio doesn't expose position directly; track via empty check.
            if s.empty() {
                let mut st = state.write();
                st.state = PlayerState::Stopped;
                st.position_secs = 0.0;
            }
        }
    }
}
