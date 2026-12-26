//! Writes the made-up game into a folder, to look at it with the engine. A number after the folder
//! adds the map `crowd` with the square of that many more brushes, to measure large maps.

use std::path::Path;

fn main() {
    let folder = std::env::args_os().nth(1);
    let folder = folder.expect("the first argument is a folder that does not exist yet");
    let folder = Path::new(&folder);
    assert!(!folder.exists(), "{} exists already", folder.display());
    headwater_test_game::write(folder);
    if let Some(side) = std::env::args().nth(2) {
        let side = side.parse().expect("the second argument is a number");
        let file = folder
            .join(headwater_test_game::GAME)
            .join("maps/crowd.bsp");
        let map = headwater_test_game::crowded_map(side);
        headwater_test_game::write_file(&file, map.encode());
    }
    println!("{}", folder.display());
}
