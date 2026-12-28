//! Fights between two players, and the rules that keep them fair.

use crate::player::{Blocked, Player, MIN_ACTIVE_HEALTH};
use crate::rng::Rng;

pub const ENERGY: u32 = 2;
/// New players are left alone for two days.
pub const NEWCOMER_SECS: u64 = 48 * 60 * 60;
/// Nobody can be attacked twice within six hours.
pub const COOLDOWN_SECS: u64 = 6 * 60 * 60;
/// Up to this respect anyone can fight anyone.
const BULLY_FLOOR: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    Attacker(Blocked),
    Yourself,
    Newcomer,
    RecentlyAttacked,
    TooWeak,
    AlreadyDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fight {
    pub attacker_won: bool,
    pub dollars: u64,
    pub damage: u32,
}

/// The attacker's chance to win, from 30 to 70 percent.
pub fn odds(attacker_respect: u32, defender_respect: u32) -> u64 {
    let diff = i64::from(attacker_respect) - i64::from(defender_respect);
    (50 + diff / 4).clamp(30, 70) as u64
}

pub fn fight(attacker: &mut Player, defender: &mut Player, now: u64, rng: &mut Rng) -> Result<Fight, Refused> {
    if attacker.name.eq_ignore_ascii_case(&defender.name) {
        return Err(Refused::Yourself);
    }
    defender.tick(now);
    if now < defender.joined_at + NEWCOMER_SECS {
        return Err(Refused::Newcomer);
    }
    if defender.attacked_at.is_some_and(|at| now < at + COOLDOWN_SECS) {
        return Err(Refused::RecentlyAttacked);
    }
    if attacker.respect > BULLY_FLOOR && defender.respect < attacker.respect / 2 {
        return Err(Refused::TooWeak);
    }
    if defender.health < MIN_ACTIVE_HEALTH {
        return Err(Refused::AlreadyDown);
    }
    attacker.spend_energy(ENERGY, now).map_err(Refused::Attacker)?;

    let attacker_won = rng.chance(odds(attacker.respect, defender.respect));
    let damage = rng.range(10, 25) as u32;
    defender.attacked_at = Some(now);
    let (winner, loser) = if attacker_won {
        (attacker, defender)
    } else {
        (defender, attacker)
    };
    // Starting a fight and winning it pays better than just defending.
    let (share, respect) = if attacker_won { (5, 5) } else { (10, 1) };
    let dollars = loser.dollars / share;
    loser.dollars -= dollars;
    loser.health = loser.health.saturating_sub(damage);
    winner.dollars += dollars;
    winner.respect += respect;
    Ok(Fight {
        attacker_won,
        dollars,
        damage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATER: u64 = NEWCOMER_SECS;

    fn pair() -> (Player, Player) {
        (Player::new("rook", 0), Player::new("viper", 0))
    }

    #[test]
    fn the_loser_pays_and_gets_hurt() {
        let (mut a, mut d) = pair();
        d.euro = 500;
        let r = fight(&mut a, &mut d, LATER, &mut Rng::new(3)).unwrap();
        assert_eq!(d.euro, 500);
        let (winner, loser) = if r.attacker_won { (&a, &d) } else { (&d, &a) };
        let (dollars, respect) = if r.attacker_won { (20, 5) } else { (10, 1) };
        assert_eq!(
            (r.dollars, winner.dollars, loser.dollars),
            (dollars, 100 + dollars, 100 - dollars)
        );
        assert_eq!(loser.health, 100 - r.damage);
        assert_eq!(winner.respect, respect);
    }

    #[test]
    fn unfair_fights_are_refused_and_cost_nothing() {
        let (mut a, mut d) = pair();
        let mut rng = Rng::new(1);
        let mut twin = Player::new("ROOK", 0);
        assert_eq!(fight(&mut a, &mut twin, LATER, &mut rng), Err(Refused::Yourself));
        assert_eq!(fight(&mut a, &mut d, LATER - 1, &mut rng), Err(Refused::Newcomer));
        a.respect = 100;
        d.respect = 10;
        assert_eq!(fight(&mut a, &mut d, LATER, &mut rng), Err(Refused::TooWeak));
        d.respect = 100;
        d.tick(LATER);
        d.health = 0;
        assert_eq!(fight(&mut a, &mut d, LATER, &mut rng), Err(Refused::AlreadyDown));
        assert_eq!(a.energy, 10);
    }

    #[test]
    fn a_target_gets_six_hours_of_peace() {
        let (mut a, mut d) = pair();
        let mut rng = Rng::new(1);
        fight(&mut a, &mut d, LATER, &mut rng).unwrap();
        assert_eq!(
            fight(&mut a, &mut d, LATER + 1, &mut rng),
            Err(Refused::RecentlyAttacked)
        );
        assert!(fight(&mut a, &mut d, LATER + COOLDOWN_SECS, &mut rng).is_ok());
    }

    #[test]
    fn odds_stay_between_thirty_and_seventy() {
        assert_eq!(
            (odds(0, 0), odds(1000, 0), odds(0, 1000), odds(40, 0)),
            (50, 70, 30, 60)
        );
    }
}
