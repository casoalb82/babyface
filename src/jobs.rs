//! Jobs: the way to earn dollars and respect.

use crate::player::{Blocked, Player};
use crate::rng::Rng;

pub const JAIL_SECS: u64 = 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Easy,
    Risky,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Paid { dollars: u64 },
    Botched,
    Hurt { health: u32 },
    Jailed,
}

impl Job {
    pub fn energy(self) -> u32 {
        match self {
            Job::Easy => 1,
            Job::Risky => 2,
        }
    }
}

pub fn run(player: &mut Player, job: Job, now: u64, rng: &mut Rng) -> Result<Outcome, Blocked> {
    player.spend_energy(job.energy(), now)?;
    let (odds, low, high, respect) = match job {
        Job::Easy => (95, 20, 40, 1),
        Job::Risky => (65, 65, 130, 3),
    };
    if rng.chance(odds) {
        let dollars = rng.range(low, high);
        player.dollars += dollars;
        player.respect += respect;
        return Ok(Outcome::Paid { dollars });
    }
    Ok(match job {
        Job::Easy => Outcome::Botched,
        Job::Risky if rng.chance(50) => {
            let health = rng.range(15, 30) as u32;
            player.health = player.health.saturating_sub(health);
            Outcome::Hurt { health }
        }
        Job::Risky => {
            player.jailed_until = now + JAIL_SECS;
            Outcome::Jailed
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_outcome_of_a_risky_job_happens_and_adds_up() {
        let (mut paid, mut hurt, mut jailed) = (0, 0, 0);
        for seed in 0..1000 {
            let mut p = Player::new("rook", 0);
            match run(&mut p, Job::Risky, 0, &mut Rng::new(seed)).unwrap() {
                Outcome::Paid { dollars } => {
                    assert!((65..=130).contains(&dollars));
                    assert_eq!((p.dollars, p.respect), (100 + dollars, 3));
                    paid += 1;
                }
                Outcome::Hurt { health } => {
                    assert_eq!(p.health, 100 - health);
                    hurt += 1;
                }
                Outcome::Jailed => {
                    assert_eq!(p.jailed_until, JAIL_SECS);
                    jailed += 1;
                }
                Outcome::Botched => panic!("a risky job is never just botched"),
            }
            assert_eq!(p.energy, 8);
        }
        assert!((600..700).contains(&paid), "{paid}");
        assert!(hurt > 100 && jailed > 100);
    }

    #[test]
    fn a_blocked_player_earns_nothing() {
        let mut p = Player::new("rook", 0);
        p.energy = 0;
        assert_eq!(run(&mut p, Job::Easy, 0, &mut Rng::new(1)), Err(Blocked::NoEnergy));
        assert_eq!(p.dollars, 100);
    }
}
