//! Saving the game in SQLite, so that nobody ever loses their points.

use std::path::Path;

use rusqlite::{params, Connection, Result};

use crate::game::Game;
use crate::player::Player;

pub struct Store(Connection);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::setup(Connection::open(path)?)
    }

    fn setup(db: Connection) -> Result<Self> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS players (
                account TEXT PRIMARY KEY, name TEXT NOT NULL,
                dollars INTEGER NOT NULL, euro INTEGER NOT NULL,
                respect INTEGER NOT NULL, health INTEGER NOT NULL, energy INTEGER NOT NULL,
                joined_at INTEGER NOT NULL, jailed_until INTEGER NOT NULL,
                attacked_at INTEGER, regen_at INTEGER NOT NULL
            )",
        )?;
        Ok(Store(db))
    }

    /// Write every player in one transaction. Rows are never deleted here.
    pub fn save(&mut self, game: &Game) -> Result<()> {
        let tx = self.0.transaction()?;
        {
            let mut insert =
                tx.prepare("INSERT OR REPLACE INTO players VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)")?;
            for (account, p) in &game.players {
                insert.execute(params![
                    account,
                    p.name,
                    p.dollars,
                    p.euro,
                    p.respect,
                    p.health,
                    p.energy,
                    p.joined_at,
                    p.jailed_until,
                    p.attacked_at,
                    p.regen_at
                ])?;
            }
        }
        tx.commit()
    }

    pub fn load(&self, seed: u64) -> Result<Game> {
        let mut game = Game::new(seed);
        let mut select = self.0.prepare("SELECT * FROM players")?;
        let rows = select.query_map([], |r| {
            let player = Player {
                name: r.get(1)?,
                dollars: r.get(2)?,
                euro: r.get(3)?,
                respect: r.get(4)?,
                health: r.get(5)?,
                energy: r.get(6)?,
                joined_at: r.get(7)?,
                jailed_until: r.get(8)?,
                attacked_at: r.get(9)?,
                regen_at: r.get(10)?,
            };
            Ok((r.get::<_, String>(0)?, player))
        })?;
        for row in rows {
            let (account, player) = row?;
            game.players.insert(account, player);
        }
        Ok(game)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Sender;

    #[test]
    fn what_is_saved_comes_back() {
        let mut store = Store::setup(Connection::open_in_memory().unwrap()).unwrap();
        let mut game = Game::new(1);
        let rook = Sender {
            nick: "Rook",
            account: Some("rook"),
        };
        game.handle(rook, "!join", 5);
        game.handle(rook, "!job risky", 10);
        store.save(&game).unwrap();
        store.save(&game).unwrap();
        assert_eq!(store.load(2).unwrap().players, game.players);
    }
}
