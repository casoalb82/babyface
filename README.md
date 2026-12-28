# Babyface

A gang war game played on IRC. You start as a nobody, do jobs, fight other
players, launder your money and, later on, run a gang and take over
districts. Every channel is a district.

Early development: the game rules come first, the IRC side after.

## Build and test

    cargo test

## Run

The server must speak TLS and offer SASL and `account-tag`, and the bot needs
a registered account.

    BABYFACE_SERVER=irc.example.org:6697 \
    BABYFACE_PASSWORD=... \
    BABYFACE_CHANNELS='#game' \
    cargo run --release --bin babyface

Optional: `BABYFACE_ADMINS` (accounts allowed to use `@pause`, `@resume` and `@stats`),
`BABYFACE_NICK`, `BABYFACE_ACCOUNT`, `BABYFACE_DB` (default
`babyface.db`) and `BABYFACE_CA` for a server with a private certificate.

## Commands

`@join` `@me` `@job easy|risky` `@fight <nick>` `@wash <amount|all>` `@top` `@help`

## License

MIT or Apache-2.0, at your option.
