use std::f64::consts::TAU;

use headwater_formats::sound::{
    Channel, Mp3Reader, Place, Samples, Scapes, Sentence, Sentences, Sound, Surfaces, attenuation,
    read_entries,
};
use headwater_test_game::{WavFile, mp3};

/// Frames of a tone.
fn tone(channels: usize, frames: usize, loudness: f64) -> Vec<i16> {
    let sample = |n: usize| {
        // The right channel goes the other way.
        let side = if n % channels == 1 { -1.0 } else { 1.0 };
        ((n / channels) as f64 * TAU / 50.0).sin() * loudness * side
    };
    (0..frames * channels).map(|n| sample(n) as i16).collect()
}

fn read(file: &WavFile) -> (Sound, Vec<String>) {
    Sound::read(file.encode()).unwrap()
}

fn words(sound: &Sound) -> Vec<i16> {
    match &sound.samples {
        Samples::Bytes(bytes) => bytes.iter().map(|b| (i16::from(*b) - 128) << 8).collect(),
        Samples::Words(words) => words.clone(),
        Samples::Mp3(_) => panic!("it is packed"),
    }
}

#[test]
fn every_kind_of_wav_is_read() {
    for (bits, channels, most) in [
        (8, 1, 256),
        (8, 2, 256),
        (16, 1, 1),
        (16, 2, 1),
        (4, 1, 700),
        (4, 2, 700),
    ] {
        // Odd on purpose.
        let samples = tone(channels, 1001, 9000.0);
        let file = WavFile {
            rate: 22_050,
            bits,
            has_odd_chunk: true,
            is_cut: true,
            ..WavFile::new(channels as u16, samples.clone())
        };
        let (sound, warnings) = read(&file);
        assert_eq!(warnings, [""; 0], "{bits} bits, {channels} channels");
        assert_eq!((sound.rate, sound.channels), (22_050, channels));
        assert_eq!(sound.frames(), Some(1001));
        assert_eq!(sound.loop_start, None);
        let errors = words(&sound).into_iter().zip(&samples);
        let worst = errors
            .map(|(a, b)| (i32::from(a) - i32::from(*b)).abs())
            .max();
        assert!(
            worst.unwrap() < most,
            "{bits} bits, {channels} channels: {worst:?}"
        );
    }
}

#[test]
fn a_wrong_size_of_a_block_does_not_matter_and_a_cut_sound_is_played_as_far_as_it_goes() {
    let file = WavFile {
        block: Some(1),
        ..WavFile::new(1, tone(1, 500, 9000.0))
    };
    assert_eq!(words(&read(&file).0), file.samples);
    let mut data = file.encode();
    data.truncate(data.len() - 101);
    let (sound, warnings) = Sound::read(data).unwrap();
    assert_eq!(words(&sound), file.samples[..449]);
    assert!(
        warnings[0].contains("899 bytes of sound instead of 1000"),
        "{warnings:?}"
    );
    let empty = read(&WavFile::new(1, Vec::new())).0;
    assert_eq!((empty.frames(), empty.loop_start), (Some(0), None));
}

#[test]
fn the_place_to_repeat_from_comes_from_either_mark() {
    for (smpl, cue, expected, is_odd) in [
        (Some(30), None, Some(30), false),
        (None, Some([40, 40]), Some(40), false),
        // Of a mark its offset counts, not its position.
        (None, Some([40, 0]), Some(0), false),
        (Some(30), Some([40, 40]), Some(30), false),
        (Some(500), None, Some(0), true),
        (None, None, None, false),
    ] {
        let file = WavFile {
            smpl,
            cue,
            ..WavFile::new(2, tone(2, 500, 9000.0))
        };
        let (sound, warnings) = read(&file);
        assert_eq!(sound.loop_start, expected, "{smpl:?} {cue:?}");
        assert_eq!(!warnings.is_empty(), is_odd, "{warnings:?}");
    }
}

#[test]
fn zeros_in_a_packed_wav_go_on_without_a_jump() {
    // The guess of the second pair is a straight line.
    let line: Vec<i16> = (0..240).map(|n| n * 100 - 9000).collect();
    let (sound, _) = read(&WavFile {
        bits: 4,
        ..WavFile::new(1, line.clone())
    });
    assert_eq!(words(&sound), line);
}

#[test]
fn an_mp3_is_unpacked_in_parts_and_gives_the_same_as_at_once() {
    let sound = Sound::read(mp3(20, 10)).unwrap().0;
    assert_eq!(
        (sound.rate, sound.channels, sound.frames()),
        (44_100, 1, None)
    );
    let Samples::Mp3(data) = &sound.samples else {
        panic!("it stays packed");
    };
    let mut reader = Mp3Reader::new();
    let mut whole = vec![[0.0; 2]; 30_000];
    let count = reader.read(data, 1, &mut whole);
    // The first frame holds notes, the title and the last 128 bytes are no sound either.
    assert_eq!(count, 20 * 1152);
    whole.truncate(count);
    assert_eq!(reader.read(data, 1, &mut [[0.0; 2]; 10]), 0);

    reader.restart();
    let mut parts = Vec::new();
    for size in [1, 700, 1152, 3, 5000].into_iter().cycle() {
        let mut part = vec![[0.0; 2]; size];
        let count = reader.read(data, 1, &mut part);
        parts.extend_from_slice(&part[..count]);
        if count < size {
            break;
        }
    }
    assert!(parts == whole);

    // Line 10 is near 785 Hz.
    let middle: Vec<f64> = whole[5000..15_000]
        .iter()
        .map(|f| f64::from(f[0]))
        .collect();
    let loudness = (middle.iter().map(|s| s * s).sum::<f64>() / 10_000.0).sqrt();
    assert!(loudness > 0.01, "{loudness}");
    let ups = middle
        .windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count();
    assert!((150..210).contains(&ups), "{ups}");
}

#[test]
fn entries_have_usual_numbers_ranges_and_words() {
    let text = br#"
"Lantern.Plain" { "wave" "plain.wav" }
"Lantern.Full"
{
	"channel"	"CHAN_BODY"
	"volume"	"0.9, 0.5"
	"soundlevel"	"SNDLvL_90dB"
	"pitch"	"95,105"
	"rndwave" { "wave" "one.wav" "wave" "two.wav" "wave" "three.wav" }
}
"Lantern.Words" { "volume" "VOL_NORM" "pitch" "PITCH_NORM" "soundlevel" "SNDLVL_NONE" "channel" "6" "wave" "a.wav" }
"Lantern.Odd" { "volume" "loud" "pitch" "0.500000" "soundlevel" "inf" "wave" "a.wav" "wave" "b.wav" }
"#;
    let (entries, warnings) = read_entries(text).unwrap();
    let entry = |name: &str| &entries.iter().find(|(own, _)| own == name).unwrap().1;
    let plain = entry("Lantern.Plain");
    assert_eq!((plain.volume, plain.pitch), ([1.0; 2], [100.0; 2]));
    assert_eq!((plain.attenuation, plain.channel), (0.8, Channel::Shared));
    let full = entry("Lantern.Full");
    assert_eq!((full.volume, full.pitch), ([0.5, 0.9], [95.0, 105.0]));
    assert_eq!((full.attenuation, full.channel), (0.5, Channel::Single(4)));
    assert_eq!(full.waves, ["one.wav", "two.wav", "three.wav"]);
    let words = entry("Lantern.Words");
    assert_eq!((words.volume, words.pitch), ([1.0; 2], [100.0; 2]));
    assert_eq!((words.attenuation, words.channel), (0.0, Channel::Shared));
    let odd = entry("Lantern.Odd");
    assert_eq!(
        (odd.volume, odd.pitch, odd.attenuation),
        ([1.0; 2], [100.0; 2], 0.8)
    );
    assert_eq!(odd.waves.len(), 2);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}

#[test]
fn levels_between_those_of_the_table_are_in_between() {
    for (level, expected) in [
        (0.0, 0.0),
        (20.0, 3.9),
        (60.0, 2.0),
        (62.0, 1.8),
        (120.0, 0.3),
        (180.0, 0.2),
    ] {
        assert!((attenuation(level) - expected).abs() < 1e-9, "{level}");
    }
}

#[test]
fn surfaces_take_over_what_they_do_not_say() {
    let mut surfaces = Surfaces::default();
    let first = br#"
"default" { "stepleft" "Any.Left" "stepright" "Any.Right" }
"metal" { "stepleft" "Metal.Left" "stepright" "Metal.Right" "break" "Metal.Break" }
"Grate" { "base" "metal" "stepright" "Grate.Right" }
"round" { "base" "trip" }
"trip" { "base" "round" }
"tin" { "break" "Tin.Break" "friction" "0.3" }
"#;
    let warnings = surfaces.add(first).unwrap();
    assert_eq!(warnings, ["round: its base trip does not come before it"]);
    let second = br#"
"metal" { "stepleft" "Newer.Left" }
"TIN" { "base" "grate" "stepleft" "Tin.Left" }
"default" { "density" "1500" }
"#;
    assert_eq!(surfaces.add(second).unwrap(), [""; 0]);
    assert_eq!(surfaces.len(), 6);
    for (name, left, right) in [
        ("METAL", "Newer.Left", "Metal.Right"),
        // It has taken over what the other one was before.
        ("grate", "Metal.Left", "Grate.Right"),
        ("tin", "Tin.Left", "Grate.Right"),
        ("round", "Any.Left", "Any.Right"),
        ("conrete", "Any.Left", "Any.Right"),
    ] {
        assert_eq!(surfaces.step(name, 0), Some(left), "{name}");
        assert_eq!(surfaces.step(name, 1), Some(right), "{name}");
    }
    assert_eq!(surfaces.breaks("grate"), Some("Metal.Break"));
    assert_eq!(surfaces.breaks("round"), None);
    // With another base it begins anew.
    assert_eq!(surfaces.breaks("tin"), Some("Metal.Break"));
    assert_eq!(surfaces.number("tin", "friction"), None);
    // What only `default` says counts for all, also for those before it.
    assert_eq!(surfaces.number("tin", "density"), Some(1500.0));
}

#[test]
fn soundscapes_contain_each_other() {
    let mut scapes = Scapes::default();
    let text = br#"
"outer"
{
	"playlooping" { "wave" "hum.wav" "volume" "0.5" }
	"playsoundscape" { "name" "INNER" "volume" "0.5" "positionoverride" "3" }
	"playsoundscape" { "name" "outer" }
	"playsoundscape" { "name" "nowhere" }
}
"shell" { "playsoundscape" { "name" "outer" "volume" "0.5" } }
"inner"
{
	"playlooping" { "wave" "fan.wav" "volume" "0.4" "position" "1" "attenuation" "1.5" }
	"playrandom" { "time" "2,4" "volume" "0.2,0.4" "pitch" "90" "pitch" "50" "position" "random" "rndwave" { "wave" "a.wav" "wave" "b.wav" } }
}
"#;
    scapes.add(text).unwrap();
    let mut warnings = Vec::new();
    assert!(scapes.get("missing", &mut warnings).is_none());
    let outer = scapes.get("Outer", &mut warnings).unwrap();
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert_eq!(outer.loops.len(), 2);
    assert_eq!(
        (outer.loops[0].place, outer.loops[0].volume),
        (Place::Around, [0.5; 2])
    );
    let fan = &outer.loops[1];
    assert_eq!(
        (fan.place, fan.volume, fan.attenuation),
        (Place::Numbered(3), [0.2; 2], 1.5)
    );
    let random = &outer.randoms[0];
    assert_eq!((random.time, random.sound.volume), ([2.0, 4.0], [0.1, 0.2]));
    assert_eq!(
        (random.sound.pitch, random.sound.waves.len()),
        ([90.0; 2], 2)
    );
    // The volumes of all that lie around it count.
    let shell = scapes.get("shell", &mut Vec::new()).unwrap();
    assert_eq!(shell.loops[1].volume, [0.1; 2]);
    // Its own places, when nobody moves them.
    let inner = scapes.get("inner", &mut warnings).unwrap();
    assert_eq!(inner.loops[0].place, Place::Numbered(1));
    assert_eq!(inner.randoms[0].sound.place, Place::Random);
}

#[test]
fn sentences_are_read_with_their_pauses_and_marks() {
    let text = b"// what the suit says
HEV_1P0 fvox/ (p140) boop, (p100) power_restored(e30 v50), ten percent! // aside
V_NAMES0 Leader {len 0.5}
V_NAMES1 hammer
A_B0 radio/vo/(v90) on1(p110) V_NAMES. standingby] {Len 1.2 closecaption Radio.Chatter}
LOST0 on1 off1 {Len 1.5}
alone
12 x/y
";
    let (sentences, warnings) = Sentences::read(text);
    let show = |group: &str| {
        let sentence = |own: &Sentence| {
            let words = own.words.iter().map(|word| {
                let [volume, pitch, part] = [word.volume, word.pitch, word.part].map(|n| n * 100.0);
                format!("{} v{volume:.0} p{pitch:.0} e{part:.0}", word.name)
            });
            let words: Vec<_> = words.collect();
            format!("{}: {} <{}>", own.folder, words.join("; "), own.caption)
        };
        let all: Vec<_> = sentences.group(group).iter().map(sentence).collect();
        all.join("\n")
    };
    // Brackets of their own count for all that follows, those of a word only for it.
    assert_eq!(
        show("hev_1p"),
        "fvox/: boop v100 p140 e100; _comma v100 p140 e100; power_restored v50 p100 e30; \
         _comma v100 p100 e100; ten v100 p100 e100; percent v100 p100 e100 <>"
    );
    assert_eq!(
        show("a_b"),
        "radio/vo/: on1 v90 p110 e100; v_names v90 p100 e100; _period v90 p100 e100; \
         standingby v90 p100 e100 <Radio.Chatter>"
    );
    let names = ": leader v100 p100 e100 <>\n: hammer v100 p100 e100 <>";
    assert_eq!(show("v_names"), names);
    assert_eq!([show("lost"), show("nobody")], ["", ""]);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("LOST0"), "{warnings:?}");
}

#[test]
fn damaged_sentences_never_break_anything() {
    let signs = b"A0 /(),.!{}pve9_ V\n\t\xff";
    let mut state = 11_u64;
    for _ in 0..3000 {
        let text = (0..200).map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695);
            signs[(state >> 33) as usize % signs.len()]
        });
        let text: Vec<_> = text.collect();
        Sentences::read(&text);
    }
    // All of these come to an end at once.
    let long = "x".repeat(10_000);
    let (sentences, _) = Sentences::read(format!("A0 a/{long} b").as_bytes());
    assert_eq!(sentences.group("a")[0].words[0].name.len(), 10_000);
    for signs in ["(", ")(", "(v", "/", "{"] {
        Sentences::read(format!("A0 a/{}", signs.repeat(400_000)).as_bytes());
    }
}

/// Not even if they contain nothing but each other: 8 at each of 5 levels are 37,448 calls.
#[test]
fn soundscapes_have_a_limit_for_all_that_is_in_them() {
    let call = |level: usize| format!("playsoundscape {{ name s{level} }}\n").repeat(8);
    let mut text: String = (0..5)
        .map(|level| format!("s{level} {{ {} }}\n", call(level + 1)))
        .collect();
    text.push_str("s5 { }\n");
    let mut scapes = Scapes::default();
    scapes.add(text.as_bytes()).unwrap();
    let mut warnings = Vec::new();
    scapes.get("s0", &mut warnings).unwrap();
    assert_eq!(
        warnings,
        ["soundscape s0: one of its sounds is one too many"]
    );
    // A single one below it is fine.
    warnings.clear();
    scapes.get("s4", &mut warnings).unwrap();
    assert_eq!(warnings, [""; 0]);
}

/// Damaged files give an error or some sound, and always come to an end.
#[test]
fn damaged_files_are_refused_or_read_but_never_break_anything() {
    let samples = tone(2, 300, 9000.0);
    let kind = |bits| WavFile {
        bits,
        smpl: Some(5),
        cue: Some([3, 3]),
        ..WavFile::new(2, samples.clone())
    };
    let mut state = 7_u64;
    let mut random = |below: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695);
        (state >> 33) as usize % below
    };
    let mut refused = 0;
    for file in [
        kind(8).encode(),
        kind(16).encode(),
        kind(4).encode(),
        mp3(2, 30),
    ] {
        for round in 0..60 {
            let mut data = file.clone();
            // The start is where all the numbers are.
            for _ in 0..1 + round % 4 {
                let place = random(if round % 2 == 0 { 120 } else { data.len() });
                data[place] = random(256) as u8;
            }
            if round % 5 == 0 {
                data.truncate(random(data.len()));
            }
            let Ok((sound, _)) = Sound::read(data) else {
                refused += 1;
                continue;
            };
            if let Samples::Mp3(data) = &sound.samples {
                let mut reader = Mp3Reader::new();
                let mut frames = vec![[0.0; 2]; 5000];
                assert!(reader.read(data, sound.channels, &mut frames) < 5000);
            } else {
                let frames = sound.frames().unwrap();
                assert!(sound.loop_start.is_none_or(|start| start < frames));
            }
        }
    }
    assert!(refused > 15, "{refused}");
    for data in [
        &b""[..],
        b"RIFF",
        b"RIFF\0\0\0\0WAVE",
        b"ID3",
        b"no sound at all",
    ] {
        assert!(Sound::read(data.to_vec()).is_err());
    }
}
