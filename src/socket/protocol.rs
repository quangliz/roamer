use crate::state::RoamerState;

#[derive(Debug, PartialEq, Eq)]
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
    let mut pairs = hex.as_bytes().chunks_exact(2);
    if !pairs.remainder().is_empty() {
        return None;
    }

    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in &mut pairs {
        let high = decode_hex_nibble(pair[0])?;
        let low = decode_hex_nibble(pair[1])?;
        bytes.push((high << 4) | low);
    }
    Some(bytes)
}

fn decode_hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_states() {
        assert_eq!(
            parse_command("STATE thinking"),
            Some(SocketCommand::State(RoamerState::Thinking))
        );
        assert_eq!(
            parse_command("STATE idle"),
            Some(SocketCommand::State(RoamerState::Walking))
        );
        assert_eq!(parse_command("STATE unknown"), None);
    }

    #[test]
    fn parses_music_flag_like_the_native_protocol() {
        assert_eq!(parse_command("MUSIC 1"), Some(SocketCommand::Music(true)));
        assert_eq!(parse_command("MUSIC 0"), Some(SocketCommand::Music(false)));
        assert_eq!(
            parse_command("MUSIC anything-else"),
            Some(SocketCommand::Music(false))
        );
    }

    #[test]
    fn decodes_lowercase_and_uppercase_text_hex() {
        assert_eq!(
            parse_command("TEXT 68656c6c6f"),
            Some(SocketCommand::Text("hello".to_string()))
        );
        assert_eq!(
            parse_command("TEXT 54455354"),
            Some(SocketCommand::Text("TEST".to_string()))
        );
    }

    #[test]
    fn rejects_malformed_hex_without_panicking() {
        assert_eq!(parse_command("TEXT f"), None);
        assert_eq!(parse_command("TEXT zz"), None);
        assert_eq!(parse_command("TEXT é"), None);
    }

    #[test]
    fn truncates_text_at_first_invalid_utf8_sequence() {
        assert_eq!(
            parse_command("TEXT 6869ff7468657265"),
            Some(SocketCommand::Text("hi".to_string()))
        );
    }
}
