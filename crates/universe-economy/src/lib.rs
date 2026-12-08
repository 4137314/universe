//! Marketplace rules, independent of any blockchain.
//!
//! Real-value trades settle on-chain (see `docs/economy.md`); this crate holds
//! the chain-agnostic rules every client and contract must agree on: what can
//! be traded and how the symbolic developer fee is split. Amounts are integer
//! base units of the settlement token (e.g. wei), so no rounding is ever lost.

use serde::{Deserialize, Serialize};

/// Hard ceiling on the developer fee: 5 %. The fee is meant to be symbolic.
pub const MAX_FEE_BPS: u16 = 500;

/// What a marketplace listing represents. Only player-made things are
/// tradeable; nothing that can be bought is unobtainable by playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    /// A crafted item instance (weapon, vehicle, tool).
    Artifact,
    /// A reusable design for weapons or vehicles.
    Blueprint,
    /// Discovered knowledge: a technology, spell or language fragment.
    Knowledge,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeeRecipient {
    /// On-chain address of a core developer's wallet.
    pub address: String,
    /// Relative share of the fee.
    pub weight: u32,
}

/// The developer fee: a share of each sale, split among core developers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeeSchedule {
    /// Fee in basis points (1 bps = 0.01 %).
    pub fee_bps: u16,
    pub recipients: Vec<FeeRecipient>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FeeError {
    #[error("fee of {0} bps exceeds the {MAX_FEE_BPS} bps ceiling")]
    TooHigh(u16),
    #[error("a non-zero fee needs at least one recipient")]
    NoRecipients,
    #[error("recipient {0} has zero weight")]
    ZeroWeight(String),
    #[error("recipient address is empty")]
    EmptyAddress,
    #[error("invalid fee schedule: {0}")]
    Parse(String),
}

/// How a sale's price is distributed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settlement {
    pub seller: u128,
    pub fees: Vec<(String, u128)>,
}

impl FeeSchedule {
    /// Parses and validates a schedule from TOML (see `config/economy.example.toml`).
    pub fn from_toml(s: &str) -> Result<Self, FeeError> {
        let schedule: Self = toml::from_str(s).map_err(|e| FeeError::Parse(e.to_string()))?;
        schedule.validate()?;
        Ok(schedule)
    }

    pub fn validate(&self) -> Result<(), FeeError> {
        if self.fee_bps > MAX_FEE_BPS {
            return Err(FeeError::TooHigh(self.fee_bps));
        }
        if self.fee_bps > 0 && self.recipients.is_empty() {
            return Err(FeeError::NoRecipients);
        }
        for r in &self.recipients {
            if r.address.trim().is_empty() {
                return Err(FeeError::EmptyAddress);
            }
            if r.weight == 0 {
                return Err(FeeError::ZeroWeight(r.address.clone()));
            }
        }
        Ok(())
    }

    /// Splits a sale price. The total is always conserved: the fee is rounded
    /// down, its remainder among recipients goes to the first recipient.
    pub fn settle(&self, price: u128) -> Result<Settlement, FeeError> {
        self.validate()?;
        let fee = price / 10_000 * u128::from(self.fee_bps)
            + price % 10_000 * u128::from(self.fee_bps) / 10_000;
        if fee == 0 {
            return Ok(Settlement {
                seller: price,
                fees: Vec::new(),
            });
        }
        let total_weight: u128 = self.recipients.iter().map(|r| u128::from(r.weight)).sum();
        let mut fees: Vec<(String, u128)> = self
            .recipients
            .iter()
            .map(|r| (r.address.clone(), fee * u128::from(r.weight) / total_weight))
            .collect();
        let distributed: u128 = fees.iter().map(|(_, a)| a).sum();
        fees[0].1 += fee - distributed;
        Ok(Settlement {
            seller: price - fee,
            fees,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schedule(bps: u16, weights: &[u32]) -> FeeSchedule {
        FeeSchedule {
            fee_bps: bps,
            recipients: weights
                .iter()
                .enumerate()
                .map(|(i, &w)| FeeRecipient {
                    address: format!("0xdev{i}"),
                    weight: w,
                })
                .collect(),
        }
    }

    #[test]
    fn one_percent_of_a_round_price() {
        let s = schedule(100, &[1]).settle(10_000).unwrap();
        assert_eq!(s.seller, 9_900);
        assert_eq!(s.fees, vec![("0xdev0".to_string(), 100)]);
    }

    #[test]
    fn total_is_always_conserved() {
        let sched = schedule(137, &[3, 2, 2]);
        for price in [0, 1, 7, 99, 10_001, 123_456_789, u128::MAX / 3, u128::MAX] {
            let s = sched.settle(price).unwrap();
            let fees: u128 = s.fees.iter().map(|(_, a)| a).sum();
            assert_eq!(s.seller + fees, price, "price {price}");
        }
    }

    #[test]
    fn rejects_greedy_or_broken_schedules() {
        assert_eq!(schedule(501, &[1]).validate(), Err(FeeError::TooHigh(501)));
        assert_eq!(schedule(100, &[]).validate(), Err(FeeError::NoRecipients));
        assert!(matches!(
            schedule(100, &[0]).validate(),
            Err(FeeError::ZeroWeight(_))
        ));
        assert!(schedule(0, &[]).validate().is_ok());
    }

    #[test]
    fn parses_toml() {
        let s = FeeSchedule::from_toml(
            r#"
            fee_bps = 100
            [[recipients]]
            address = "0xabc"
            weight = 1
            "#,
        )
        .unwrap();
        assert_eq!(s.fee_bps, 100);
    }
}
