//! Laundering: dollars become euro that nobody can take, for a price.

use crate::player::Player;

pub const FEE_PERCENT: u64 = 20;
pub const MINIMUM: u64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    TooLittle,
    NotEnoughDollars,
    InJail,
}

/// Returns the euro received.
pub fn wash(player: &mut Player, dollars: u64, now: u64) -> Result<u64, Refused> {
    if player.jailed_until > now {
        return Err(Refused::InJail);
    }
    if dollars < MINIMUM {
        return Err(Refused::TooLittle);
    }
    if dollars > player.dollars {
        return Err(Refused::NotEnoughDollars);
    }
    // In u128 so that a huge amount cannot overflow; the result rounds down.
    let euro = (u128::from(dollars) * u128::from(100 - FEE_PERCENT) / 100) as u64;
    player.dollars -= dollars;
    player.euro = player.euro.saturating_add(euro);
    Ok(euro)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn washing_costs_a_fifth() {
        let mut p = Player::new("rook", 0);
        assert_eq!(wash(&mut p, 100, 0), Ok(80));
        assert_eq!((p.dollars, p.euro), (0, 80));
    }

    #[test]
    fn bad_amounts_change_nothing() {
        let mut p = Player::new("rook", 0);
        assert_eq!(wash(&mut p, 9, 0), Err(Refused::TooLittle));
        assert_eq!(wash(&mut p, 101, 0), Err(Refused::NotEnoughDollars));
        p.jailed_until = 10;
        assert_eq!(wash(&mut p, 50, 0), Err(Refused::InJail));
        assert_eq!((p.dollars, p.euro), (100, 0));
    }
}
