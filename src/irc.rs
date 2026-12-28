//! The IRC side of the bot, as lines in and lines out. No sockets here.

use std::collections::VecDeque;

use crate::game::{Game, Sender};

const REPLY_WINDOW_SECS: u64 = 10;
/// Replies per channel in one window: the bot never floods.
const REPLIES_PER_WINDOW: usize = 5;

#[derive(Debug, Clone)]
pub struct Settings {
    pub nick: String,
    pub account: String,
    pub password: String,
    pub channels: Vec<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub send: Vec<String>,
    /// A command changed the game, so it is time to save.
    pub save: bool,
}

pub struct Session {
    settings: Settings,
    capabilities: String,
    recent: Vec<(String, VecDeque<u64>)>,
}

struct Message<'a> {
    account: Option<&'a str>,
    nick: &'a str,
    command: &'a str,
    params: Vec<&'a str>,
}

fn parse(mut line: &str) -> Option<Message<'_>> {
    let mut account = None;
    if let Some(rest) = line.strip_prefix('@') {
        let (tags, rest) = rest.split_once(' ')?;
        account = tags.split(';').find_map(|t| t.strip_prefix("account="));
        line = rest;
    }
    let mut nick = "";
    if let Some(rest) = line.strip_prefix(':') {
        let (prefix, rest) = rest.split_once(' ')?;
        nick = prefix.split('!').next().unwrap_or("");
        line = rest;
    }
    let (head, trailing) = match line.split_once(" :") {
        Some((head, trailing)) => (head, Some(trailing)),
        None => (line, None),
    };
    let mut words = head.split_whitespace();
    let command = words.next()?;
    let mut params: Vec<&str> = words.collect();
    params.extend(trailing);
    Some(Message {
        account,
        nick,
        command,
        params,
    })
}

fn base64(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let mut n = 0u32;
        for i in 0..3 {
            n = (n << 8) | u32::from(*chunk.get(i).unwrap_or(&0));
        }
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

impl Session {
    pub fn new(settings: Settings) -> Self {
        Session {
            settings,
            capabilities: String::new(),
            recent: Vec::new(),
        }
    }

    /// The first lines to send after connecting.
    pub fn hello(&self) -> Vec<String> {
        let nick = &self.settings.nick;
        vec![
            "CAP LS 302".to_string(),
            format!("NICK {nick}"),
            format!("USER babyface 0 * :{nick}, a gang war game"),
        ]
    }

    /// Handle one line from the server. An error means: disconnect.
    pub fn receive(&mut self, game: &mut Game, line: &str, now: u64) -> Result<Step, String> {
        let mut step = Step::default();
        let Some(m) = parse(line.trim_end_matches(['\r', '\n'])) else {
            return Ok(step);
        };
        let last = m.params.last().copied().unwrap_or("");
        match m.command {
            "PING" => step.send.push(format!("PONG :{last}")),
            "CAP" => match m.params.get(1).copied() {
                Some("LS") => {
                    self.capabilities.push_str(last);
                    self.capabilities.push(' ');
                    // A "*" before the list means that more lines follow.
                    if m.params.get(2) != Some(&"*") {
                        let has = |name| {
                            self.capabilities
                                .split_whitespace()
                                .any(|c| c.split('=').next() == Some(name))
                        };
                        if !has("sasl") || !has("account-tag") {
                            return Err("the server lacks sasl or account-tag".to_string());
                        }
                        step.send.push("CAP REQ :sasl account-tag".to_string());
                    }
                }
                Some("ACK") => step.send.push("AUTHENTICATE PLAIN".to_string()),
                Some("NAK") => return Err("the server refused the capabilities".to_string()),
                _ => {}
            },
            "AUTHENTICATE" if last == "+" => {
                let s = &self.settings;
                let secret = base64(format!("{0}\0{0}\0{1}", s.account, s.password).as_bytes());
                // SASL payloads go in pieces of 400; a full last piece is closed with "+".
                for piece in secret.as_bytes().chunks(400) {
                    step.send
                        .push(format!("AUTHENTICATE {}", String::from_utf8_lossy(piece)));
                }
                if secret.len().is_multiple_of(400) {
                    step.send.push("AUTHENTICATE +".to_string());
                }
            }
            "903" => step.send.push("CAP END".to_string()),
            "902" | "904" | "905" => return Err("SASL login failed".to_string()),
            "433" => return Err("the nick is in use".to_string()),
            "001" => step
                .send
                .extend(self.settings.channels.iter().map(|c| format!("JOIN {c}"))),
            // Mark ourselves as a bot, if the server has such a mode.
            "005" => {
                if let Some(mode) = m.params.iter().find_map(|p| p.strip_prefix("BOT=")) {
                    step.send.push(format!("MODE {} +{mode}", self.settings.nick));
                }
            }
            "PRIVMSG" => self.chat(game, &m, now, &mut step),
            _ => {}
        }
        Ok(step)
    }

    fn chat(&mut self, game: &mut Game, m: &Message<'_>, now: u64, step: &mut Step) {
        let (Some(&channel), Some(&text)) = (m.params.first(), m.params.get(1)) else {
            return;
        };
        let ours = self.settings.channels.iter().any(|c| c.eq_ignore_ascii_case(channel));
        if !ours || !text.starts_with('@') || m.nick.eq_ignore_ascii_case(&self.settings.nick) {
            return;
        }
        // Checked before the game runs: an ignored command must not change anything.
        let key = channel.to_ascii_lowercase();
        let index = self.recent.iter().position(|(c, _)| *c == key).unwrap_or_else(|| {
            self.recent.push((key, VecDeque::new()));
            self.recent.len() - 1
        });
        let times = &mut self.recent[index].1;
        while times.front().is_some_and(|&t| now >= t + REPLY_WINDOW_SECS) {
            times.pop_front();
        }
        if times.len() >= REPLIES_PER_WINDOW {
            return;
        }
        if let Some(reply) = game.handle(
            Sender {
                nick: m.nick,
                account: m.account,
            },
            text,
            now,
        ) {
            times.push_back(now);
            step.send
                .push(format!("PRIVMSG {channel} :{}", reply.replace(['\r', '\n'], " ")));
            step.save = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session::new(Settings {
            nick: "Babyface".into(),
            account: "Babyface".into(),
            password: "secret".into(),
            channels: vec!["#test".into()],
        })
    }

    fn feed(s: &mut Session, g: &mut Game, line: &str) -> Vec<String> {
        s.receive(g, line, 0).unwrap().send
    }

    #[test]
    fn logs_in_with_sasl_then_joins() {
        let (mut s, mut g) = (session(), Game::new(1));
        assert!(feed(&mut s, &mut g, ":irc CAP * LS * :sasl=PLAIN multi-prefix").is_empty());
        assert_eq!(
            feed(&mut s, &mut g, ":irc CAP * LS :account-tag"),
            ["CAP REQ :sasl account-tag"]
        );
        assert_eq!(
            feed(&mut s, &mut g, ":irc CAP * ACK :sasl account-tag"),
            ["AUTHENTICATE PLAIN"]
        );
        let auth = feed(&mut s, &mut g, "AUTHENTICATE +");
        assert_eq!(auth, ["AUTHENTICATE QmFieWZhY2UAQmFieWZhY2UAc2VjcmV0"]);
        assert_eq!(feed(&mut s, &mut g, ":irc 903 Babyface :ok"), ["CAP END"]);
        assert_eq!(feed(&mut s, &mut g, ":irc 001 Babyface :Welcome"), ["JOIN #test"]);
        assert_eq!(feed(&mut s, &mut g, "PING :abc"), ["PONG :abc"]);
    }

    #[test]
    fn gives_up_when_it_cannot_log_in() {
        let (mut s, mut g) = (session(), Game::new(1));
        assert!(s.receive(&mut g, ":irc 904 Babyface :SASL failed", 0).is_err());
        assert!(s.receive(&mut g, ":irc CAP * LS :multi-prefix", 0).is_err());
    }

    #[test]
    fn answers_commands_with_the_account_from_the_tag() {
        let (mut s, mut g) = (session(), Game::new(1));
        let out = feed(&mut s, &mut g, "@time=x;account=rk :rook!u@h PRIVMSG #test :@join");
        assert!(out[0].starts_with("PRIVMSG #test :rook: welcome"), "{out:?}");
        assert!(g.players.contains_key("rk"));
        assert!(feed(&mut s, &mut g, ":x!u@h PRIVMSG #test :@join")[0].contains("register"));
        assert!(feed(&mut s, &mut g, ":x!u@h PRIVMSG #other :@join").is_empty());
        assert!(feed(&mut s, &mut g, ":x!u@h PRIVMSG Babyface :@join").is_empty());
        assert!(feed(&mut s, &mut g, ":x!u@h PRIVMSG #test :hi all").is_empty());
    }

    #[test]
    fn stops_answering_instead_of_flooding() {
        let (mut s, mut g) = (session(), Game::new(1));
        let line = ":x!u@h PRIVMSG #test :@help";
        let sent: usize = (0..20).map(|_| feed(&mut s, &mut g, line).len()).sum();
        assert_eq!(sent, 5);
        assert_eq!(s.receive(&mut g, line, 10).unwrap().send.len(), 1);
    }

    #[test]
    fn base64_pads_correctly() {
        assert_eq!(
            (base64(b"a"), base64(b"ab"), base64(b"abc")),
            ("YQ==".into(), "YWI=".into(), "YWJj".into())
        );
    }
}
