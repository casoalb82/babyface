//! A player: money, respect, health and energy.

pub const START_DOLLARS: u64 = 100;
pub const MAX_ENERGY: u32 = 10;
pub const MAX_HEALTH: u32 = 100;
/// One point of energy (and a bit of health) every half hour.
pub const REGEN_SECS: u64 = 30 * 60;
pub const HEALTH_PER_REGEN: u32 = 5;
/// Below this health a player is in no shape to do anything.
pub const MIN_ACTIVE_HEALTH: u32 = 20;

/// Times are seconds since any fixed point, passed in by the caller.
#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    pub name: String,
    /// Street money: earned on jobs, lost in fights.
    pub dollars: u64,
    /// Laundered money: nobody can take it from you.
    pub euro: u64,
    pub respect: u32,
    pub health: u32,
    pub energy: u32,
    pub joined_at: u64,
    pub jailed_until: u64,
    pub attacked_at: Option<u64>,
    /// When the next point of energy started counting.
    pub regen_at: u64,
}

/// Why a player cannot act right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    InJail { seconds_left: u64 },
    TooHurt,
    NoEnergy,
}

impl Player {
    pub fn new(name: &str, now: u64) -> Self {
        Player {
            name: name.to_string(),
            dollars: START_DOLLARS,
            euro: 0,
            respect: 0,
            health: MAX_HEALTH,
            energy: MAX_ENERGY,
            joined_at: now,
            jailed_until: 0,
            attacked_at: None,
            regen_at: now,
        }
    }

    /// Give back the energy and health earned since the last call.
    pub fn tick(&mut self, now: u64) {
        let steps = now.saturating_sub(self.regen_at) / REGEN_SECS;
        if steps == 0 {
            return;
        }
        let steps32 = u32::try_from(steps).unwrap_or(u32::MAX);
        self.energy = self.energy.saturating_add(steps32).min(MAX_ENERGY);
        self.health = self
            .health
            .saturating_add(steps32.saturating_mul(HEALTH_PER_REGEN))
            .min(MAX_HEALTH);
        self.regen_at += steps * REGEN_SECS;
    }

    /// Check that the player can act, then pay the energy for it.
    pub fn spend_energy(&mut self, cost: u32, now: u64) -> Result<(), Blocked> {
        self.tick(now);
        if self.jailed_until > now {
            return Err(Blocked::InJail {
                seconds_left: self.jailed_until - now,
            });
        }
        if self.health < MIN_ACTIVE_HEALTH {
            return Err(Blocked::TooHurt);
        }
        if self.energy < cost {
            return Err(Blocked::NoEnergy);
        }
        // Regeneration counts from the moment something stops being full.
        if self.energy == MAX_ENERGY && self.health == MAX_HEALTH {
            self.regen_at = now;
        }
        self.energy -= cost;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_player_starts_fresh() {
        let p = Player::new("rook", 0);
        assert_eq!((p.dollars, p.euro, p.respect, p.health, p.energy), (100, 0, 0, 100, 10));
    }

    #[test]
    fn energy_comes_back_one_point_every_half_hour() {
        let mut p = Player::new("rook", 0);
        p.spend_energy(5, 0).unwrap();
        p.tick(REGEN_SECS - 1);
        assert_eq!(p.energy, 5);
        p.tick(2 * REGEN_SECS);
        assert_eq!(p.energy, 7);
        p.tick(100 * REGEN_SECS);
        assert_eq!(p.energy, MAX_ENERGY);
    }

    #[test]
    fn a_long_idle_time_is_not_banked() {
        let mut p = Player::new("rook", 0);
        let later = 100 * REGEN_SECS + 10;
        p.spend_energy(5, later).unwrap();
        p.tick(later + REGEN_SECS - 1);
        assert_eq!(p.energy, 5);
    }

    #[test]
    fn jail_injuries_and_tiredness_block_actions() {
        let mut p = Player::new("rook", 0);
        p.jailed_until = 60;
        assert_eq!(p.spend_energy(1, 0), Err(Blocked::InJail { seconds_left: 60 }));
        p.jailed_until = 0;
        p.health = 10;
        assert_eq!(p.spend_energy(1, 0), Err(Blocked::TooHurt));
        p.health = MAX_HEALTH;
        p.energy = 1;
        assert_eq!(p.spend_energy(2, 0), Err(Blocked::NoEnergy));
    }
}
