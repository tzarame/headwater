//! What soldiers say by radio, out of single words. `docs/formats/sound.md`, 6.6.

mod common;

use common::{Play, SCRIPT, assert_near, entity, steady};

const SENTENCES: &str = "
COMBINE_ALERT0 vo/(v50) V_LOCATION_MAP__S. (v100) second(e50), nothing third(p200)
METROPOLICE_MONST_PLAYER0 vo/(v50) V_LOCATION_MAP__S. (v100) second(e50), nothing third(p200)
V_MAPNAME0 default
V_MAPNAME1 own
V_LOCATION_MAP00S0 second
V_LOCATION_MAP01S0 first
";

#[test]
fn a_phrase_is_one_sound_out_of_its_words() {
    let soldier = full_loudness("npc_combine_s", "combine_alert");
    let policeman = full_loudness("npc_metropolice", "metropolice_monst_player");
    // Each has a loudness of his own.
    assert_near(policeman / soldier, 0.5, 0.05);
}

/// How loud somebody of this class says the loudest word. The map is called `own`.
fn full_loudness(class: &str, group: &str) -> f64 {
    let voice = |name: &str, volume: &str| {
        format!(
            r#""{name}.SentenceParameters" {{ "channel" "CHAN_VOICE" "volume" "{volume}" "pitch" "100"
            "soundlevel" "SNDLVL_90dB" "wave" "vo/no.wav" }}"#
        )
    };
    let voice = voice("NPC_Combine", "0.80") + &voice("NPC_MetroPolice", "0.40");
    let silence = headwater_test_game::WavFile::new(1, vec![0; 8_820]).encode();
    let soldier = entity(&[
        ("classname", class),
        ("origin", "300 0 1"),
        ("angles", "0 180 0"),
    ]);
    let files = [
        ("scripts/sentences.txt", SENTENCES.into()),
        ("scripts/sounds.txt", format!("{SCRIPT}{voice}").into()),
        ("sound/vo/first.wav", steady(0.3, false)),
        ("sound/vo/second.wav", steady(0.4, false)),
        ("sound/vo/third.wav", steady(0.4, false)),
        ("sound/vo/_comma.wav", silence.clone()),
        ("sound/vo/_period.wav", silence),
    ];
    let mut play = Play::new([0.0; 3], &[], &[], &soldier, &files);
    // Only words that somebody can say are missed.
    let warnings = &play.game.timing.warnings;
    let warnings: Vec<_> = warnings
        .iter()
        .filter(|own| own.contains("nothing"))
        .collect();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].ends_with(": vo/nothing.wav"), "{warnings:?}");

    let mut times = 0;
    while play.count(group) == 0 {
        play.wait(0.01);
        times += 1;
        assert!(times < 300, "{:?}", play.names());
    }
    let mut loud = vec![play.loudness()[0]];
    for _ in 0..150 {
        play.wait(0.01);
        loud.push(play.loudness()[0]);
    }
    // The first word is half as loud as the others. After it comes a pause of 0.2 seconds, and only half
    // of the next one is heard. What the game does not have is left out, and what is higher is shorter.
    let at = |time: f64| loud[(time * 100.0) as usize];
    let full = at(0.6);
    assert!(full > 0.01, "{loud:?}");
    for (time, share) in [
        (0.1, 0.5),
        (0.25, 0.5),
        (0.4, 0.0),
        (0.55, 1.0),
        (0.65, 1.0),
        (0.8, 0.0),
        (0.95, 1.0),
        (1.05, 1.0),
        (1.2, 0.0),
    ] {
        assert_near(at(time) / full, share, 0.05);
    }
    // Twice as high: its wave goes up and down twice as often.
    let crossings = |time: f64| {
        let from = play.heard.len() - 44_100 * 151 / 100 + (time * 44_100.0) as usize;
        let frames = &play.heard[from..from + 4_410];
        let pairs = frames.windows(2);
        pairs
            .filter(|pair| (pair[0][0] > 0.0) != (pair[1][0] > 0.0))
            .count() as f64
    };
    assert_near(crossings(0.95) / crossings(0.55), 2.0, 0.1);
    full
}
