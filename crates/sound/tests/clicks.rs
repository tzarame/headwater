//! The sounds of a menu.

use headwater_files::Game;
use headwater_sound::{Click, Clicks, RATE};
use headwater_test_game::{GAME, WavFile, temporary, write_file};

#[test]
fn a_menu_is_heard_as_far_as_the_game_has_sounds_for_it() {
    let dir = temporary();
    let file = |name: &str, level: i16| {
        // Half as many frames in a second, so it takes a tenth of one.
        let sound = WavFile {
            rate: RATE / 2,
            ..WavFile::new(1, vec![level; RATE as usize / 20])
        };
        let path = format!("{GAME}/sound/ui/{name}.wav");
        write_file(&dir.path().join(path), sound.encode());
    };
    file("buttonrollover", 8000);
    file("buttonclick", 16_000);
    let game = Game::open(dir.path(), GAME).unwrap();
    let (mut clicks, mut mixer, warnings) = Clicks::new(&game, 1.0);
    let [warning] = &warnings[..] else {
        panic!("{warnings:?}");
    };
    assert!(warning.contains("buttonclickrelease.wav"), "{warning}");

    let mut frames = vec![[0.0; 2]; RATE as usize / 20];
    let mut loudness = |mixer: &mut headwater_sound::Mixer| {
        mixer.mix(&mut frames);
        let [left, right] = frames[frames.len() / 2];
        assert_eq!(left, right);
        left
    };
    assert_eq!(loudness(&mut mixer), 0.0);
    clicks.play(Click::Release, 1.0);
    assert_eq!(loudness(&mut mixer), 0.0);
    clicks.play(Click::Over, 1.0);
    let over = loudness(&mut mixer);
    assert!(over > 0.1, "{over}");
    // It ends.
    loudness(&mut mixer);
    assert_eq!(loudness(&mut mixer), 0.0);
    clicks.play(Click::Press, 0.5);
    assert!((loudness(&mut mixer) - over).abs() < 0.001);
    // Any number of them are no reason to stop, and there is room again later.
    for _ in 0..100 {
        clicks.play(Click::Over, 0.01);
    }
    for _ in 0..4 {
        loudness(&mut mixer);
    }
    clicks.play(Click::Over, 1.0);
    assert!((loudness(&mut mixer) - over).abs() < 0.001);
    clicks.play(Click::Over, 0.0);
}
