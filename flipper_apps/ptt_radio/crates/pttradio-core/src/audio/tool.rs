use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{pcm_bytes, AudioBackend, AudioError, AudioState, Levels, BLOCK_SAMPLES, DEVICE_RATE};

pub(crate) fn tool_present(tool: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {tool}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Which command line a backend uses for its two directions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Alsa,
    Pulse,
}

impl ToolKind {
    fn capture_tool(self) -> &'static str {
        match self {
            ToolKind::Alsa => "arecord",
            ToolKind::Pulse => "parec",
        }
    }

    fn playback_tool(self) -> &'static str {
        match self {
            ToolKind::Alsa => "aplay",
            ToolKind::Pulse => "pacat",
        }
    }

    fn capture_args(self, device: &str) -> Vec<String> {
        match self {
            ToolKind::Pulse => {
                let mut args = vec![
                    "--format=s16le".to_owned(),
                    format!("--rate={DEVICE_RATE}"),
                    "--channels=1".to_owned(),
                    "--raw".to_owned(),
                    "--latency-msec=20".to_owned(),
                ];
                if !device.is_empty() && device != "default" {
                    args.push(format!("--device={device}"));
                }
                args
            }
            ToolKind::Alsa => vec![
                "-q".to_owned(),
                "-t".to_owned(),
                "raw".to_owned(),
                "-f".to_owned(),
                "S16_LE".to_owned(),
                "-r".to_owned(),
                DEVICE_RATE.to_string(),
                "-c".to_owned(),
                "1".to_owned(),
                "-D".to_owned(),
                device.to_owned(),
                "--period-time=20000".to_owned(),
                "--buffer-time=100000".to_owned(),
            ],
        }
    }

    fn playback_args(self, device: &str) -> Vec<String> {
        match self {
            ToolKind::Pulse => {
                let mut args = vec![
                    "--playback".to_owned(),
                    "--format=s16le".to_owned(),
                    format!("--rate={DEVICE_RATE}"),
                    "--channels=1".to_owned(),
                    "--raw".to_owned(),
                    "--latency-msec=20".to_owned(),
                ];
                if !device.is_empty() && device != "default" {
                    args.push(format!("--device={device}"));
                }
                args
            }
            ToolKind::Alsa => vec![
                "-q".to_owned(),
                "-t".to_owned(),
                "raw".to_owned(),
                "-f".to_owned(),
                "S16_LE".to_owned(),
                "-r".to_owned(),
                DEVICE_RATE.to_string(),
                "-c".to_owned(),
                "1".to_owned(),
                "-D".to_owned(),
                device.to_owned(),
                "--period-time=20000".to_owned(),
                "--buffer-time=100000".to_owned(),
            ],
        }
    }
}

/// A backend built on two child processes.
pub struct ToolBackend {
    pub kind: ToolKind,
    pub input_device: String,
    pub output_device: String,
    pub capture: bool,
    pub state: Arc<AudioState>,
    playback: Mutex<Option<ChildStdin>>,
    children: Mutex<Vec<Child>>,
    reader: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl ToolBackend {
    pub fn new(kind: ToolKind, input_device: &str, output_device: &str, capture: bool) -> Self {
        Self {
            kind,
            input_device: input_device.to_owned(),
            output_device: output_device.to_owned(),
            capture,
            state: Arc::new(AudioState::default()),
            playback: Mutex::new(None),
            children: Mutex::new(Vec::new()),
            reader: Mutex::new(None),
        }
    }

    pub fn name(&self) -> &'static str {
        match self.kind {
            ToolKind::Alsa => "ALSA",
            ToolKind::Pulse => "PipeWire/Pulse",
        }
    }

    fn spawn_capture(&self) -> Result<(), AudioError> {
        let tool = self.kind.capture_tool();
        let mut child = Command::new(tool)
            .args(self.kind.capture_args(&self.input_device))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|source| AudioError::Spawn { tool, source })?;
        let mut stdout = child.stdout.take().expect("piped stdout");
        self.children.lock().unwrap().push(child);

        // The blocks are read on this thread so the link's own thread never waits
        // for the child: `read_capture` takes them off the shared queue.
        let block_bytes = BLOCK_SAMPLES * 2;
        let state = Arc::clone(&self.state);
        let reader = std::thread::Builder::new()
            .name("audio-capture".into())
            .spawn(move || {
                let mut buf = vec![0u8; block_bytes];
                while !state.stopping() {
                    let mut filled = 0;
                    while filled < buf.len() {
                        match stdout.read(&mut buf[filled..]) {
                            Ok(0) => return,
                            Ok(n) => filled += n,
                            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                            Err(_) => return,
                        }
                    }
                    let pcm: Vec<i16> = buf
                        .chunks_exact(2)
                        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                        .collect();
                    state.push_capture(pcm);
                }
            })
            .ok();
        *self.reader.lock().unwrap() = reader;
        Ok(())
    }

    fn spawn_playback(&self) -> Result<(), AudioError> {
        let tool = self.kind.playback_tool();
        let mut child = Command::new(tool)
            .args(self.kind.playback_args(&self.output_device))
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|source| AudioError::Spawn { tool, source })?;
        let stdin = child.stdin.take().expect("piped stdin");
        self.children.lock().unwrap().push(child);
        *self.playback.lock().unwrap() = Some(stdin);
        Ok(())
    }
}

impl AudioBackend for ToolBackend {
    fn start(&self) -> Result<(), AudioError> {
        let playback_tool = self.kind.playback_tool();
        let capture_tool = self.kind.capture_tool();
        if !tool_present(playback_tool) {
            return Err(AudioError::MissingTool {
                tool: playback_tool,
            });
        }
        if self.capture && !tool_present(capture_tool) {
            return Err(AudioError::MissingTool { tool: capture_tool });
        }
        self.state.begin();
        self.spawn_playback()?;
        if self.capture {
            self.spawn_capture()?;
        }
        Ok(())
    }

    fn stop(&self) {
        self.state.halt();
        if let Some(handle) = self.reader.lock().unwrap().take() {
            let _ = handle.join();
        }
        *self.playback.lock().unwrap() = None;
        for child in self.children.lock().unwrap().iter_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.children.lock().unwrap().clear();
    }

    fn read_capture(&self, timeout: Duration) -> Option<Vec<i16>> {
        self.state.take_capture(timeout)
    }

    fn flush_capture(&self) {
        self.state.clear_queue();
    }

    fn write_playback(&self, pcm: &[i16]) {
        if pcm.is_empty() {
            return;
        }
        self.state.set_playback_levels(pcm);
        if let Some(stdin) = self.playback.lock().unwrap().as_mut() {
            // A closed pipe means the player died; the next start() reports it.
            let _ = stdin.write_all(&pcm_bytes(pcm));
        }
    }

    fn levels(&self) -> Levels {
        self.state.levels()
    }

    fn device_in(&self) -> String {
        if self.capture {
            self.input_device.clone()
        } else {
            "none (no capture)".to_owned()
        }
    }

    fn device_out(&self) -> String {
        self.output_device.clone()
    }

    fn capture_enabled(&self) -> bool {
        self.capture
    }
}

/// Ask Pulse for the running server's default device, so the panel shows a name.
pub(crate) fn resolve_pulse(device: &str, kind: &str) -> String {
    if !device.is_empty() && device != "default" {
        return device.to_owned();
    }
    let arg = if kind == "source" {
        "get-default-source"
    } else {
        "get-default-sink"
    };
    Command::new("pactl")
        .arg(arg)
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "default".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tool_arguments_name_the_device_only_when_it_is_not_the_default() {
        let default_args = ToolKind::Pulse.capture_args("default");
        assert!(!default_args.iter().any(|a| a.starts_with("--device=")));
        let named = ToolKind::Pulse.capture_args("PTT_TX.monitor");
        assert!(named.contains(&"--device=PTT_TX.monitor".to_owned()));
    }
}
