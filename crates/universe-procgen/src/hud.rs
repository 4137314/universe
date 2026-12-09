//! What the HUD can show, decided by the gear worn.

use serde::{Deserialize, Serialize};

use crate::artefact::Kind;
use crate::craft::Gear;

/// The helmet's HUD hardware.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Helmet {
    /// Worlds from before the crash story: everything.
    #[default]
    Intact,
    /// After the crash: crosshair, vitals and thoughts only.
    Cracked,
    /// Head-up display: compass and status.
    Mk1,
    /// Mk1 plus a spectrometer: what the looked-at block is made of.
    Mk2,
}

impl Helmet {
    /// Better helmets rank higher.
    #[must_use]
    pub fn rank(self) -> u8 {
        match self {
            Helmet::Cracked => 0,
            Helmet::Mk1 => 1,
            Helmet::Mk2 => 2,
            Helmet::Intact => 3,
        }
    }

    /// The helmet a gear item is, if it is one.
    #[must_use]
    pub fn of(gear: Gear) -> Option<Helmet> {
        match gear {
            Gear::HelmetMk1 => Some(Helmet::Mk1),
            Gear::HelmetMk2 => Some(Helmet::Mk2),
            Gear::WristComputer => None,
        }
    }
}

/// HUD modules available.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "one flag per module")]
pub struct Modules {
    pub compass: bool,
    pub status: bool,
    pub scanner: bool,
    /// Knowledge progress and summaries.
    pub progress: bool,
    pub memories: bool,
    /// Reading data drives and terminals.
    pub drives: bool,
}

/// What a helmet and an optional wrist computer can show.
#[must_use]
pub fn modules(helmet: Helmet, wrist: bool) -> Modules {
    let all = helmet == Helmet::Intact;
    let hud = helmet.rank() >= Helmet::Mk1.rank();
    Modules {
        compass: hud,
        status: hud,
        scanner: helmet.rank() >= Helmet::Mk2.rank(),
        progress: all || wrist,
        memories: all || wrist,
        drives: all || wrist,
    }
}

/// Whether an artefact can be read with these modules (devices are
/// dismantled instead).
#[must_use]
pub fn can_read(kind: Kind, m: Modules) -> bool {
    match kind {
        Kind::Book => true,
        Kind::Drive | Kind::Terminal => m.drives,
        Kind::Device => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_has_every_module() {
        let all = Modules {
            compass: true,
            status: true,
            scanner: true,
            progress: true,
            memories: true,
            drives: true,
        };
        assert_eq!(modules(Helmet::Intact, false), all);
        assert_eq!(Helmet::default(), Helmet::Intact);
    }

    #[test]
    fn cracked_shows_nothing_extra() {
        assert_eq!(modules(Helmet::Cracked, false), Modules::default());
        let wrist = modules(Helmet::Cracked, true);
        assert!(wrist.progress && wrist.memories && wrist.drives && !wrist.compass);
        let mk1 = modules(Helmet::Mk1, false);
        assert!(mk1.compass && mk1.status && !mk1.scanner && !mk1.memories);
        assert!(modules(Helmet::Mk2, false).scanner);
    }

    #[test]
    fn reading_needs_the_right_gear() {
        let none = modules(Helmet::Cracked, false);
        let wrist = modules(Helmet::Cracked, true);
        assert!(can_read(Kind::Book, none));
        assert!(!can_read(Kind::Drive, none) && !can_read(Kind::Terminal, none));
        assert!(can_read(Kind::Drive, wrist) && can_read(Kind::Terminal, wrist));
        assert!(!can_read(Kind::Device, wrist));
    }

    #[test]
    fn helmet_ranks() {
        let order = [Helmet::Cracked, Helmet::Mk1, Helmet::Mk2, Helmet::Intact];
        assert!(order.windows(2).all(|w| w[0].rank() < w[1].rank()));
        assert_eq!(Helmet::of(Gear::HelmetMk2), Some(Helmet::Mk2));
        assert_eq!(Helmet::of(Gear::WristComputer), None);
    }
}
