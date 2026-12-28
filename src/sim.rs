//! Plays whole seasons with fixed habits, to see whether one of them wins too easily.

use crate::jobs::{self, Job};
use crate::player::{Player, REGEN_SECS};
use crate::rng::Rng;
use crate::{fight, wash};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Habit {
    /// Easy jobs only.
    Careful,
    /// Risky jobs only.
    Reckless,
    /// Fights whenever allowed, easy jobs otherwise.
    Brawler,
}

pub const HABITS: [Habit; 3] = [Habit::Careful, Habit::Reckless, Habit::Brawler];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Average {
    pub money: u64,
    pub respect: u64,
}

/// `per_habit` players of each habit play for `days` days, washing once a day.
pub fn season(per_habit: usize, days: u64, seed: u64) -> [Average; 3] {
    let mut rng = Rng::new(seed);
    let mut players: Vec<Player> = (0..per_habit * HABITS.len())
        .map(|i| Player::new(&format!("p{i}"), 0))
        .collect();
    let steps_per_day = 24 * 60 * 60 / REGEN_SECS;
    for step in 1..=days * steps_per_day {
        let now = step * REGEN_SECS;
        for i in 0..players.len() {
            // A blocked action is simply a lost turn.
            match HABITS[i % HABITS.len()] {
                Habit::Careful => {
                    let _ = jobs::run(&mut players[i], Job::Easy, now, &mut rng);
                }
                Habit::Reckless => {
                    let _ = jobs::run(&mut players[i], Job::Risky, now, &mut rng);
                }
                Habit::Brawler => {
                    let other = rng.range(0, players.len() as u64 - 1) as usize;
                    if !brawl(&mut players, i, other, now, &mut rng) {
                        let _ = jobs::run(&mut players[i], Job::Easy, now, &mut rng);
                    }
                }
            }
            if step % steps_per_day == 0 {
                let dollars = players[i].dollars;
                let _ = wash::wash(&mut players[i], dollars, now);
            }
        }
    }
    let mut out = [Average::default(); 3];
    for (i, p) in players.iter().enumerate() {
        out[i % 3].money += p.dollars + p.euro;
        out[i % 3].respect += u64::from(p.respect);
    }
    for a in &mut out {
        a.money /= per_habit.max(1) as u64;
        a.respect /= per_habit.max(1) as u64;
    }
    out
}

fn brawl(players: &mut [Player], me: usize, other: usize, now: u64, rng: &mut Rng) -> bool {
    if me == other {
        return false;
    }
    let (low, high) = players.split_at_mut(me.max(other));
    let (a, d) = if me < other {
        (&mut low[me], &mut high[0])
    } else {
        (&mut high[0], &mut low[other])
    };
    fight::fight(a, d, now, rng).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_gives_the_same_season() {
        assert_eq!(season(5, 7, 42), season(5, 7, 42));
    }

    #[test]
    fn risky_jobs_pay_a_little_more_than_easy_ones() {
        for seed in [1, 2, 3] {
            let [careful, reckless, _] = season(50, 30, seed);
            let percent = reckless.money * 100 / careful.money;
            assert!((103..=125).contains(&percent), "{percent}");
        }
    }

    #[test]
    fn fighting_is_the_way_to_respect_and_jobs_to_money() {
        for seed in [1, 2, 3] {
            let [careful, _, brawler] = season(50, 30, seed);
            assert!(brawler.respect > careful.respect, "{brawler:?} {careful:?}");
            assert!(brawler.money * 100 >= careful.money * 75, "{brawler:?} {careful:?}");
        }
    }

    #[test]
    fn every_habit_gets_somewhere() {
        for a in season(20, 30, 7) {
            assert!(a.money > 1000 && a.respect > 100, "{a:?}");
        }
    }
}
