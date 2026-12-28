use babyface::sim::{season, HABITS};

fn main() {
    let days = std::env::args().nth(1).and_then(|d| d.parse().ok()).unwrap_or(30);
    println!("{days} days, 100 players per habit");
    for (habit, a) in HABITS.iter().zip(season(100, days, 1)) {
        println!("{habit:?}: money {}, respect {}", a.money, a.respect);
    }
}
