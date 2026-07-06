use crate::state::RoamerState;

#[derive(Debug)]
pub enum SocketCommand {
    State(RoamerState),
    Music(bool),
    Text(String),
}

pub fn parse_command(line: &str) -> Option<SocketCommand> {
    if let Some(state_str) = line.strip_prefix("STATE ") {
        let state = match state_str.trim() {
            "thinking" => RoamerState::Thinking,
            "looping" => RoamerState::Looping,
            "streaming" => RoamerState::Streaming,
            "done" => RoamerState::Done,
            "idle" => RoamerState::Walking, // C code maps idle to walking
            _ => return None,
        };
        Some(SocketCommand::State(state))
    } else if let Some(music_str) = line.strip_prefix("MUSIC ") {
        let music = music_str.trim() == "1";
        Some(SocketCommand::Music(music))
    } else if let Some(hex_str) = line.strip_prefix("TEXT ") {
        if let Some(bytes) = decode_hex(hex_str.trim()) {
            // Validate and convert UTF-8
            let text = match String::from_utf8(bytes) {
                Ok(s) => s,
                Err(e) => {
                    let valid_len = e.utf8_error().valid_up_to();
                    let valid_bytes = e.into_bytes();
                    String::from_utf8_lossy(&valid_bytes[..valid_len]).into_owned()
                }
            };
            Some(SocketCommand::Text(text))
        } else {
            None
        }
    } else {
        None
    }
}

fn decode_hex(hex: &str) -> Option<Vec<u8>> {
    if hex.len() % 2 != 0 {
        return None;
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    let chars: Vec<char> = hex.chars().collect();
    for i in (0..hex.len()).step_by(2) {
        let high = chars[i].to_digit(16)?;
        let low = chars[i + 1].to_digit(16)?;
        bytes.push(((high << 4) | low) as u8);
    }
    Some(bytes)
}
