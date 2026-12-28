//! The commands players type, and what Babyface answers.

use std::collections::{BTreeMap, BTreeSet};

use crate::fight::{self, Refused};
use crate::jobs::{self, Job, Outcome};
use crate::player::{Blocked, Player};
use crate::rng::Rng;
use crate::wash;

/// Every player, keyed by services account: one character per account.
#[derive(Debug, Clone)]
pub struct Game {
    pub players: BTreeMap<String, Player>,
    /// Accounts, in lower case, that may run the admin commands.
    pub admins: BTreeSet<String>,
    paused: bool,
    rng: Rng,
}

/// Who typed a line. Without a registered account there is no character.
#[derive(Debug, Clone, Copy)]
pub struct Sender<'a> {
    pub nick: &'a str,
    pub account: Option<&'a str>,
}

const COMMANDS: &str = "!join !me !job easy|risky !fight <nick> !wash <amount|all> !top";
const WIN: [&str; 3] = ["Too slow.", "Stay down.", "That was almost cute."];
const LOSE: [&str; 3] = ["Aww, did that hurt?", "Bad idea, sweetheart.", "Go home, rookie."];

impl Game {
    pub fn new(seed: u64) -> Self {
        Game {
            players: BTreeMap::new(),
            admins: BTreeSet::new(),
            paused: false,
            rng: Rng::new(seed),
        }
    }

    /// Answer one line of chat. Lines that are not commands get no answer.
    pub fn handle(&mut self, from: Sender<'_>, line: &str, now: u64) -> Option<String> {
        let mut words = line.split_whitespace();
        let command = words.next()?.to_ascii_lowercase();
        let arg = words.next().unwrap_or("").to_ascii_lowercase();
        let nick = from.nick;
        if command.starts_with('!') {
            self.rename(from);
        }
        if matches!(command.as_str(), "!pause" | "!resume" | "!stats") {
            return self.admin(from, &command);
        }
        // While paused nothing moves, and the bot stays quiet.
        if self.paused {
            return None;
        }
        match command.as_str() {
            "!help" => Some(format!("{nick}: {COMMANDS}")),
            "!top" => Some(self.top()),
            "!join" => Some(self.join(from, now)),
            "!me" | "!job" | "!fight" | "!wash" => {
                let account = match from.account {
                    Some(a) if self.players.contains_key(&a.to_ascii_lowercase()) => a.to_ascii_lowercase(),
                    _ => return Some(format!("{nick}: who are you? Type !join first.")),
                };
                Some(match command.as_str() {
                    "!me" => self.me(&account, now),
                    "!job" => self.job(&account, nick, &arg, now),
                    "!fight" => self.fight(&account, nick, &arg, now),
                    _ => self.wash(&account, nick, &arg, now),
                })
            }
            _ => None,
        }
    }

    /// Everyone else gets no answer at all.
    fn admin(&mut self, from: Sender<'_>, command: &str) -> Option<String> {
        let account = from.account?.to_ascii_lowercase();
        if !self.admins.contains(&account) {
            return None;
        }
        let nick = from.nick;
        Some(match command {
            "!pause" => {
                self.paused = true;
                format!("{nick}: the streets are closed.")
            }
            "!resume" => {
                self.paused = false;
                format!("{nick}: the streets are open.")
            }
            _ => {
                let state = if self.paused { "paused" } else { "running" };
                format!("{nick}: {} players, game {state}.", self.players.len())
            }
        })
    }

    /// Follow a player to a new nick. A nick belongs to whoever is using it now.
    fn rename(&mut self, from: Sender<'_>) {
        let account = from.account.map(str::to_ascii_lowercase);
        for (key, player) in &mut self.players {
            if Some(key) == account.as_ref() {
                player.name = from.nick.to_string();
            } else if player.name.eq_ignore_ascii_case(from.nick) {
                player.name = key.clone();
            }
        }
    }

    fn join(&mut self, from: Sender<'_>, now: u64) -> String {
        let nick = from.nick;
        let Some(account) = from.account else {
            return format!("{nick}: register your nick first, then we talk.");
        };
        let key = account.to_ascii_lowercase();
        if self.players.contains_key(&key) {
            return format!("{nick}: you are already in. No second chances.");
        }
        self.players.insert(key, Player::new(nick, now));
        format!("{nick}: welcome to the street. Here is $100, try not to cry.")
    }

    fn me(&mut self, account: &str, now: u64) -> String {
        let Some(p) = self.players.get_mut(account) else {
            return String::new();
        };
        p.tick(now);
        format!(
            "{}: ${} | €{} | respect {} | health {} | energy {}",
            p.name, p.dollars, p.euro, p.respect, p.health, p.energy
        )
    }

    fn job(&mut self, account: &str, nick: &str, arg: &str, now: u64) -> String {
        let job = match arg {
            "easy" | "" => Job::Easy,
            "risky" => Job::Risky,
            _ => return format!("{nick}: !job easy or !job risky."),
        };
        let Some(p) = self.players.get_mut(account) else {
            return String::new();
        };
        match jobs::run(p, job, now, &mut self.rng) {
            Ok(Outcome::Paid { dollars }) => format!("{nick}: nice work, ${dollars} in your pocket."),
            Ok(Outcome::Botched) => format!("{nick}: you botched it. Embarrassing."),
            Ok(Outcome::Hurt { health }) => format!("{nick}: it went wrong, you lose {health} health."),
            Ok(Outcome::Jailed) => format!("{nick}: busted! One hour inside."),
            Err(why) => blocked(nick, why),
        }
    }

    fn fight(&mut self, account: &str, nick: &str, target: &str, now: u64) -> String {
        let found = self
            .players
            .iter()
            .find(|(_, p)| p.name.eq_ignore_ascii_case(target))
            .map(|(k, _)| k.clone());
        let Some(other) = found else {
            return format!("{nick}: nobody by that name on these streets.");
        };
        if other == account {
            return format!("{nick}: hitting yourself? Seek help.");
        }
        // Both fighters are needed at once, so the defender steps out of the map for a moment.
        let Some(mut defender) = self.players.remove(&other) else {
            return String::new();
        };
        let result = self
            .players
            .get_mut(account)
            .map(|a| fight::fight(a, &mut defender, now, &mut self.rng));
        let name = defender.name.clone();
        self.players.insert(other, defender);
        match result {
            Some(Ok(f)) => {
                let taunts = if f.attacker_won { WIN } else { LOSE };
                let taunt = taunts[self.rng.range(0, 2) as usize];
                let (winner, loser) = if f.attacker_won {
                    (nick, name.as_str())
                } else {
                    (name.as_str(), nick)
                };
                format!("{winner} beats {loser} and takes ${}. {taunt}", f.dollars)
            }
            Some(Err(Refused::Attacker(why))) => blocked(nick, why),
            Some(Err(Refused::Newcomer)) => format!("{nick}: {name} is new around here. Hands off."),
            Some(Err(Refused::RecentlyAttacked)) => format!("{nick}: {name} just had a beating. Wait."),
            Some(Err(Refused::TooWeak)) => format!("{nick}: pick on someone your size."),
            Some(Err(Refused::AlreadyDown)) => format!("{nick}: {name} is already on the floor."),
            Some(Err(Refused::Yourself)) | None => String::new(),
        }
    }

    fn wash(&mut self, account: &str, nick: &str, arg: &str, now: u64) -> String {
        let Some(p) = self.players.get_mut(account) else {
            return String::new();
        };
        let amount = if arg == "all" {
            Some(p.dollars)
        } else {
            arg.trim_start_matches('$').parse().ok()
        };
        let Some(amount) = amount else {
            return format!("{nick}: !wash <amount> or !wash all.");
        };
        match wash::wash(p, amount, now) {
            Ok(euro) => format!("{nick}: washed ${amount}, you got €{euro}. Don't ask where it went."),
            Err(wash::Refused::TooLittle) => format!("{nick}: ${} or nothing.", wash::MINIMUM),
            Err(wash::Refused::NotEnoughDollars) => format!("{nick}: you don't have that much. Nice try."),
            Err(wash::Refused::InJail) => format!("{nick}: no laundry service in jail."),
        }
    }

    fn top(&self) -> String {
        let mut players: Vec<&Player> = self.players.values().collect();
        if players.is_empty() {
            return "The streets are empty. Type !join.".to_string();
        }
        players.sort_by(|a, b| b.respect.cmp(&a.respect).then_with(|| a.name.cmp(&b.name)));
        let list: Vec<String> = players
            .iter()
            .take(5)
            .enumerate()
            .map(|(i, p)| format!("{}. {} ({})", i + 1, p.name, p.respect))
            .collect();
        format!("Top: {}", list.join(", "))
    }
}

fn blocked(nick: &str, why: Blocked) -> String {
    match why {
        Blocked::InJail { seconds_left } => {
            format!("{nick}: you are inside for {} more minutes.", seconds_left.div_ceil(60))
        }
        Blocked::TooHurt => format!("{nick}: look at you. Heal first."),
        Blocked::NoEnergy => format!("{nick}: you are beat. Come back later."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * 60 * 60;

    fn say(g: &mut Game, nick: &str, line: &str, now: u64) -> String {
        g.handle(
            Sender {
                nick,
                account: Some(nick),
            },
            line,
            now,
        )
        .unwrap_or_default()
    }

    #[test]
    fn a_character_needs_an_account_and_there_is_only_one() {
        let mut g = Game::new(1);
        let guest = Sender {
            nick: "guest",
            account: None,
        };
        assert!(g.handle(guest, "!join", 0).unwrap().contains("register"));
        assert!(say(&mut g, "rook", "!me", 0).contains("!join first"));
        assert!(say(&mut g, "rook", "!JOIN", 0).contains("welcome"));
        assert!(say(&mut g, "Rook", "!join", 0).contains("already"));
        assert_eq!(g.players.len(), 1);
    }

    #[test]
    fn a_changed_nick_keeps_the_same_character() {
        let mut g = Game::new(1);
        say(&mut g, "rook", "!join", 0);
        let away = Sender {
            nick: "rook_away",
            account: Some("rook"),
        };
        assert!(g.handle(away, "!me", 0).unwrap().contains("$100"));
    }

    #[test]
    fn fights_find_players_by_the_nick_they_use_now() {
        let mut g = Game::new(1);
        say(&mut g, "rook", "!join", 0);
        say(&mut g, "viper", "!join", 0);
        g.handle(
            Sender {
                nick: "snake",
                account: Some("viper"),
            },
            "!me",
            0,
        );
        assert!(say(&mut g, "rook", "!fight snake", 3 * DAY).contains("takes $"));
        g.handle(
            Sender {
                nick: "snake",
                account: None,
            },
            "!top",
            3 * DAY,
        );
        assert_eq!(g.players["viper"].name, "viper");
    }

    #[test]
    fn only_admins_can_pause_the_game() {
        let mut g = Game::new(1);
        g.admins.insert("boss".to_string());
        assert_eq!(say(&mut g, "rook", "!pause", 0), "");
        assert!(say(&mut g, "Boss", "!pause", 0).contains("closed"));
        assert_eq!(say(&mut g, "rook", "!join", 0), "");
        assert!(g.players.is_empty());
        assert!(say(&mut g, "Boss", "!stats", 0).contains("0 players, game paused"));
        let impostor = Sender {
            nick: "boss",
            account: None,
        };
        assert_eq!(g.handle(impostor, "!resume", 0), None);
        say(&mut g, "Boss", "!resume", 0);
        assert!(say(&mut g, "rook", "!join", 0).contains("welcome"));
    }

    #[test]
    fn chat_that_is_not_a_command_is_ignored() {
        let mut g = Game::new(1);
        assert_eq!(
            g.handle(
                Sender {
                    nick: "a",
                    account: None
                },
                "hello there",
                0
            ),
            None
        );
        assert_eq!(
            g.handle(
                Sender {
                    nick: "a",
                    account: None
                },
                "",
                0
            ),
            None
        );
    }

    #[test]
    fn a_fight_moves_money_between_the_two() {
        let mut g = Game::new(1);
        say(&mut g, "rook", "!join", 0);
        say(&mut g, "viper", "!join", 0);
        assert!(say(&mut g, "rook", "!fight viper", 0).contains("new around here"));
        assert!(say(&mut g, "rook", "!fight VIPER", 3 * DAY).contains("takes $"));
        assert_eq!(g.players.values().map(|p| p.dollars).sum::<u64>(), 200);
        assert!(say(&mut g, "rook", "!fight ghost", 3 * DAY).contains("nobody"));
        assert!(say(&mut g, "rook", "!fight rook", 3 * DAY).contains("yourself"));
    }

    #[test]
    fn washing_and_the_top_list() {
        let mut g = Game::new(1);
        say(&mut g, "rook", "!join", 0);
        assert!(say(&mut g, "rook", "!wash all", 0).contains("€80"));
        assert!(say(&mut g, "rook", "!wash lots", 0).contains("!wash <amount>"));
        assert_eq!(say(&mut g, "rook", "!top", 0), "Top: 1. rook (0)");
    }
}
