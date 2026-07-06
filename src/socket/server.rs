use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::io::{self, Read};
use crate::state::{Roamer, RoamerState, SPEECH_TIMER};
use crate::state::transition::roamer_set_agent_state;
use crate::socket::protocol::{parse_command, SocketCommand};

pub struct SocketServer {
    pub listener: UnixListener,
    pub client: Option<UnixStream>,
    pub buffer: Vec<u8>,
}

impl SocketServer {
    pub fn new() -> Result<Self, String> {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        let socket_dir = format!("{}/.roamer", home);
        let _ = std::fs::create_dir_all(&socket_dir);
        let socket_path = format!("{}/roamer.sock", socket_dir);

        let path = Path::new(&socket_path);
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }

        let listener = UnixListener::bind(path)
            .map_err(|e| format!("Failed to bind UNIX socket: {}", e))?;
        
        listener.set_nonblocking(true)
            .map_err(|e| format!("Failed to set listener non-blocking: {}", e))?;

        Ok(Self {
            listener,
            client: None,
            buffer: Vec::new(),
        })
    }

    pub fn handle_connections(&mut self) {
        match self.listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(true);
                self.client = Some(stream);
                self.buffer.clear();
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
                self.client = Some(client); // Put it back

                // Process all complete lines
                while let Some(pos) = self.buffer.iter().position(|&b| b == b'\n') {
                    let line_bytes = self.buffer.drain(..=pos).collect::<Vec<u8>>();
                    // Exclude the newline char
                    if let Ok(line_str) = std::str::from_utf8(&line_bytes[..line_bytes.len() - 1]) {
                        if let Some(cmd) = parse_command(line_str) {
                            self.execute_command(r, cmd);
                        }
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
