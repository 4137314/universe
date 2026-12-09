//! Game messages exchanged between peers playing the same world.
//!
//! Compact little-endian binary, one gossipsub topic per world. Every decoder
//! treats input as hostile: lengths, ranges and enums are validated, and
//! anything malformed is an error, never a panic.

/// Highest voxel material id a peer may send (exclusive).
pub const MATERIALS: u8 = 21;
/// Longest chat line, in bytes.
pub const MAX_CHAT: usize = 200;
/// Longest player name, in bytes.
pub const MAX_NAME: usize = 24;
/// Edits further than this from the origin on any axis are rejected.
pub const MAX_COORD: i32 = 1 << 24;

/// One message on a world topic.
#[derive(Debug, Clone, PartialEq)]
pub enum GameMessage {
    /// Where a player is and how they look; sent ~10 times a second.
    Pose {
        pos: [f64; 3],
        yaw: f32,
        pitch: f32,
        skin: u32,
        /// The move under way as a wire id (0 = none; see `MoveId::act`).
        act: u8,
        /// Milliseconds into that move.
        act_t: u16,
        name: String,
    },
    /// A voxel changed.
    Edit { cell: [i32; 3], voxel: u8 },
    /// A chat line.
    Chat(String),
}

/// Why a message was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProtocolError {
    #[error("empty message")]
    Empty,
    #[error("unknown message kind {0}")]
    Kind(u8),
    #[error("message has the wrong length")]
    Length,
    #[error("value out of range")]
    Range,
    #[error("text is not valid UTF-8")]
    Utf8,
}

/// The gossipsub topic of a world. Generation 1 keeps the original name so
/// older builds still meet; later generations get their own topic.
#[must_use]
pub fn world_topic(seed: u64, generation: u8) -> String {
    let base = format!(
        "universe/v{}/world/{seed:016x}",
        universe_core::PROTOCOL_VERSION
    );
    if generation <= 1 {
        base
    } else {
        format!("{base}/g{generation}")
    }
}

const POSE: u8 = 1;
const EDIT: u8 = 2;
const CHAT: u8 = 3;
/// Kind, position, yaw, pitch, skin and the name length.
const POSE_FIXED: usize = 1 + 24 + 8 + 4 + 3 + 1;

/// Little-endian reader over a byte slice that fails instead of panicking.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], ProtocolError> {
        let (head, rest) = self.0.split_at_checked(N).ok_or(ProtocolError::Length)?;
        self.0 = rest;
        head.try_into().map_err(|_| ProtocolError::Length)
    }

    fn f64(&mut self) -> Result<f64, ProtocolError> {
        let v = f64::from_le_bytes(self.take()?);
        if v.is_finite() {
            Ok(v)
        } else {
            Err(ProtocolError::Range)
        }
    }

    fn f32(&mut self) -> Result<f32, ProtocolError> {
        let v = f32::from_le_bytes(self.take()?);
        if v.is_finite() {
            Ok(v)
        } else {
            Err(ProtocolError::Range)
        }
    }

    fn i32(&mut self) -> Result<i32, ProtocolError> {
        Ok(i32::from_le_bytes(self.take()?))
    }

    fn done(&self) -> Result<(), ProtocolError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(ProtocolError::Length)
        }
    }
}

fn text(bytes: &[u8], max: usize) -> Result<String, ProtocolError> {
    if bytes.len() > max {
        return Err(ProtocolError::Length);
    }
    String::from_utf8(bytes.to_vec()).map_err(|_| ProtocolError::Utf8)
}

/// Truncates to at most `max` bytes on a character boundary.
fn clip(s: &str, max: usize) -> &str {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

impl GameMessage {
    /// Encodes the message; over-long names are clipped so the result always
    /// decodes (chat lines are not, so the receiver can reject spam).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            GameMessage::Pose {
                pos,
                yaw,
                pitch,
                skin,
                act,
                act_t,
                name,
            } => {
                let name = clip(name, MAX_NAME);
                out.push(POSE);
                for p in pos {
                    out.extend_from_slice(&p.to_le_bytes());
                }
                out.extend_from_slice(&yaw.to_le_bytes());
                out.extend_from_slice(&pitch.to_le_bytes());
                out.extend_from_slice(&skin.to_le_bytes());
                out.push(*act);
                out.extend_from_slice(&act_t.to_le_bytes());
                out.push(name.len() as u8);
                out.extend_from_slice(name.as_bytes());
            }
            GameMessage::Edit { cell, voxel } => {
                out.push(EDIT);
                for c in cell {
                    out.extend_from_slice(&c.to_le_bytes());
                }
                out.push(*voxel);
            }
            GameMessage::Chat(line) => {
                out.push(CHAT);
                out.extend_from_slice(line.as_bytes());
            }
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let (&kind, rest) = bytes.split_first().ok_or(ProtocolError::Empty)?;
        let mut r = Reader(rest);
        match kind {
            POSE => {
                if bytes.len() < POSE_FIXED {
                    return Err(ProtocolError::Length);
                }
                let pos = [r.f64()?, r.f64()?, r.f64()?];
                let (yaw, pitch) = (r.f32()?, r.f32()?);
                let skin = u32::from_le_bytes(r.take()?);
                let [act] = r.take()?;
                let act_t = u16::from_le_bytes(r.take()?);
                let [len] = r.take()?;
                let name = text(r.0, MAX_NAME)?;
                if name.len() != usize::from(len) {
                    return Err(ProtocolError::Length);
                }
                let limit = f64::from(MAX_COORD);
                if pos.iter().any(|p| p.abs() > limit) {
                    return Err(ProtocolError::Range);
                }
                Ok(GameMessage::Pose {
                    pos,
                    yaw,
                    pitch,
                    skin,
                    act,
                    act_t,
                    name,
                })
            }
            EDIT => {
                let cell = [r.i32()?, r.i32()?, r.i32()?];
                let [voxel] = r.take()?;
                r.done()?;
                if voxel >= MATERIALS || cell.iter().any(|c| c.unsigned_abs() > MAX_COORD as u32) {
                    return Err(ProtocolError::Range);
                }
                Ok(GameMessage::Edit { cell, voxel })
            }
            CHAT => Ok(GameMessage::Chat(text(rest, MAX_CHAT)?)),
            other => Err(ProtocolError::Kind(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose() -> GameMessage {
        GameMessage::Pose {
            pos: [12.5, 40.0, -7_000.25],
            yaw: 1.25,
            pitch: -0.5,
            skin: 42,
            act: 0,
            act_t: 0,
            name: "Ada".into(),
        }
    }

    #[test]
    fn pose_round_trips_with_act() {
        let m = GameMessage::Pose {
            pos: [1.0, 2.0, 3.0],
            yaw: 0.5,
            pitch: 0.25,
            skin: 0,
            act: 7,
            act_t: 1234,
            name: "Bo".into(),
        };
        assert_eq!(GameMessage::decode(&m.encode()), Ok(m));
    }

    #[test]
    fn messages_round_trip() {
        for m in [
            pose(),
            GameMessage::Edit {
                cell: [-5, 64, 1_000_000],
                voxel: 8,
            },
            GameMessage::Chat("ciao, viaggiatore ✦".into()),
        ] {
            assert_eq!(GameMessage::decode(&m.encode()), Ok(m.clone()), "{m:?}");
        }
    }

    #[test]
    fn poses_are_small() {
        assert!(
            pose().encode().len() <= 48,
            "{} bytes",
            pose().encode().len()
        );
    }

    #[test]
    fn hostile_input_is_rejected() {
        assert_eq!(GameMessage::decode(&[]), Err(ProtocolError::Empty));
        assert_eq!(GameMessage::decode(&[77]), Err(ProtocolError::Kind(77)));
        let pose = pose().encode();
        assert_eq!(
            GameMessage::decode(&pose[..pose.len() - 1]),
            Err(ProtocolError::Length)
        );
        let bad_voxel = GameMessage::Edit {
            cell: [0, 0, 0],
            voxel: MATERIALS,
        };
        assert_eq!(
            GameMessage::decode(&bad_voxel.encode()),
            Err(ProtocolError::Range)
        );
        let far = GameMessage::Edit {
            cell: [MAX_COORD + 1, 0, 0],
            voxel: 1,
        };
        assert_eq!(
            GameMessage::decode(&far.encode()),
            Err(ProtocolError::Range)
        );
        let spam = GameMessage::Chat("x".repeat(MAX_CHAT + 1));
        assert_eq!(
            GameMessage::decode(&spam.encode()),
            Err(ProtocolError::Length)
        );
        let mut nan = pose.clone();
        nan[1..9].copy_from_slice(&f64::NAN.to_le_bytes());
        assert_eq!(GameMessage::decode(&nan), Err(ProtocolError::Range));
        assert_eq!(
            GameMessage::decode(&[3, 0xff, 0xfe]),
            Err(ProtocolError::Utf8)
        );
    }

    #[test]
    fn topics_separate_generations() {
        assert_eq!(
            world_topic(7, 1),
            format!(
                "universe/v{}/world/{:016x}",
                universe_core::PROTOCOL_VERSION,
                7
            )
        );
        assert_ne!(world_topic(7, 2), world_topic(7, 1));
    }

    #[test]
    fn topics_separate_worlds_and_versions() {
        assert_ne!(world_topic(1, 1), world_topic(2, 1));
        assert!(world_topic(1, 1).contains(&universe_core::PROTOCOL_VERSION.to_string()));
    }
}
