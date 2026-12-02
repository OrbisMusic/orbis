use super::mixes::hero_picks;
use orbis_types::Mix;

fn mix(key: &str) -> Mix {
    Mix {
        key: key.into(),
        art: 0,
        first: String::new(),
        last: String::new(),
        genre: String::new(),
        description: String::new(),
        ids: Vec::new(),
        cover_path: None,
    }
}

#[test]
fn hero_shows_top_picks_in_order_else_everything() {
    let keys = ["daylist", "genre:A", "genre:B", "genre:C", "genre:D", "repeat", "favorites", "discover", "slow"];
    let mixes: Vec<Mix> = keys.iter().map(|k| mix(k)).collect();
    let visible: Vec<(usize, &Mix)> = mixes.iter().enumerate().collect();
    assert_eq!(hero_picks(&visible), vec![0, 1, 2, 3, 7, 5]);
    let seeds = [mix("seed:a"), mix("seed:b")];
    let visible: Vec<(usize, &Mix)> = seeds.iter().enumerate().collect();
    assert_eq!(hero_picks(&visible), vec![0, 1]);
}
