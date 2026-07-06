use crate::socket::protocol::{SocketCommand, parse_command};
use crate::state::transition::roamer_set_agent_state;
use crate::state::{Roamer, RoamerState, SPEECH_TIMER};
use std::io::{self, Read};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

const COMMAND_BUFFER_LIMIT: usize = 16 * 1024;

pub struct SocketServer {
    pub listener: UnixListener,
    pub client: Option<UnixStream>,
    pub buffer: Vec<u8>,
    socket_path: PathBuf,
}

impl SocketServer {
    pub fn new() -> Result<Self, String> {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        let socket_path = PathBuf::from(home).join(".roamer").join("roamer.sock");
        Self::bind(socket_path)
    }

    fn bind(socket_path: PathBuf) -> Result<Self, String> {
        if let Some(socket_dir) = socket_path.parent() {
            std::fs::create_dir_all(socket_dir)
                .map_err(|e| format!("Failed to create socket directory: {}", e))?;
        }

        let path = Path::new(&socket_path);
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }

        let listener =
            UnixListener::bind(path).map_err(|e| format!("Failed to bind UNIX socket: {}", e))?;

        if let Err(e) = listener.set_nonblocking(true) {
            let _ = std::fs::remove_file(path);
            return Err(format!("Failed to set listener non-blocking: {}", e));
        }

        Ok(Self {
            listener,
            client: None,
            buffer: Vec::new(),
            socket_path,
        })
    }

    pub fn handle_connections(&mut self) {
        match self.listener.accept() {
            Ok((stream, _)) => {
                if stream.set_nonblocking(true).is_ok() {
                    self.client = Some(stream);
                    self.buffer.clear();
                }
            }
            Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(_) => {}
        }
    }

    pub fn handle_client_data(&mut self, r: &mut Roamer) {
        let mut client = match self.client.take() {
            Some(c) => c,
            None => return,
        };

        let mut read_buf = [0u8; 1024];
        match client.read(&mut read_buf) {
            Ok(0) => {
                // Client disconnected
                self.buffer.clear();
            }
            Ok(n) => {
                self.buffer.extend_from_slice(&read_buf[..n]);
                if self.buffer.len() > COMMAND_BUFFER_LIMIT {
                    self.buffer.clear();
                    return;
                }

                self.client = Some(client); // Put it back

                // Process all complete lines
                while let Some(pos) = self.buffer.iter().position(|&b| b == b'\n') {
                    let line_bytes = self.buffer.drain(..=pos).collect::<Vec<u8>>();
                    // Exclude the newline char
                    if let Ok(line_str) = std::str::from_utf8(&line_bytes[..line_bytes.len() - 1])
                        && let Some(cmd) = parse_command(line_str)
                    {
                        self.execute_command(r, cmd);
                    }
                }
            }
            Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {
                self.client = Some(client); // Put it back
            }
            Err(_) => {
                // Error reading
                self.buffer.clear();
            }
        }
    }

    fn execute_command(&self, r: &mut Roamer, cmd: SocketCommand) {
        match cmd {
            SocketCommand::State(new_state) => {
                if new_state != r.state {
                    roamer_set_agent_state(r, new_state);
                }
            }
            SocketCommand::Music(music) => {
                r.music_playing = music;
            }
            SocketCommand::Emote(emote) => {
                if let Some(slug) = emote.slug {
                    r.emote_slug = slug;
                    r.emote_timer = emote.duration_frames.unwrap_or(0);
                } else {
                    r.emote_slug.clear();
                    r.emote_timer = 0;
                }
            }
            SocketCommand::Text(text) => {
                r.speech_text = text;
                r.speech_active = true;
                r.speech_timer = SPEECH_TIMER;
                if r.state != RoamerState::Thinking
                    && r.state != RoamerState::Looping
                    && r.state != RoamerState::Streaming
                    && r.state != RoamerState::Done
                {
                    roamer_set_agent_state(r, RoamerState::Speaking);
                }
            }
        }
    }
}

impl Drop for SocketServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket_path);
    }
}
