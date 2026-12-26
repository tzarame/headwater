//! The files behind the menu of the test game: lines, texts, chapters, pictures and keys. Nothing of it
//! is written unless a test asks for it. `docs/behaviour/menu-saves.md`, sections 1 and 2.

use std::path::Path;

use crate::{Encoding, GAME, MAP, TextureFile, write_file};

/// In another order than it is shown, with lines that the engine does not know.
pub const ENTRIES: &str = r##""GameMenu"
{
	"1" { "label" "#GameUI_GameMenu_Quit" "command" "Quit" "InGameOrder" "100" }
	"2" { "label" "#GameUI_GameMenu_ResumeGame" "command" "ResumeGame" "InGameOrder" "10" "OnlyInGame" "1" }
	"3" { "label" "#GameUI_GameMenu_NewGame" "command" "OpenNewGameDialog" "InGameOrder" "20" "NotInGame" "1" }
	"4" { "label" "#GameUI_GameMenu_LoadGame" "command" "OpenLoadGameDialog" "InGameOrder" "30" }
	"5" { "label" "#Lantern_VR" "command" "engine vr_activate" "InGameOrder" "50" }
	"6" { "label" "#GameUI_GameMenu_Options" "command" "OpenOptionsDialog" "InGameOrder" "90" }
	"7" { "label" "#GameUI_GameMenu_ReturnToMainMenu" "command" "OpenMainMenuDialog" "InGameOrder" "99" "OnlyInGame" "1" }
}"##;

/// The longest lines are as wide as those of the game (1.5).
const ENGLISH: &[(&str, &str)] = &[
    ("GameUI_GameMenu_NewGame", "BEGIN ANEW"),
    ("GameUI_GameMenu_Options", "CHOICES"),
    ("GameUI_GameMenu_ReturnToMainMenu", "BACK TO THE FIRST MENU"),
    ("GameUI_GameMenu_Quit", "LEAVE"),
    ("GameUI_Language_English", "English"),
    ("GameUI_Language_Russian", "Russian"),
    ("Valve_Move_Forward", "Go ahead"),
];
const RUSSIAN: &[(&str, &str)] = &[
    ("GameUI_GameMenu_NewGame", "НАЧАТЬ СНАЧАЛА"),
    (
        "GameUI_GameMenu_ReturnToMainMenu",
        "ВЕРНУТЬСЯ К ПЕРВОМУ МЕНЮ",
    ),
    ("GameUI_Language_English", "Английский"),
    ("GameUI_Language_Russian", "Русский"),
];
/// Letters that the engine does not have.
const JAPANESE: &[(&str, &str)] = &[("GameUI_GameMenu_NewGame", "\u{30cb}\u{30e5}")];

/// Titles of chapters, in English and in Russian. Another game that this one stands on has its own.
const TITLES: [&[(&str, &str)]; 2] = [
    &[
        ("Common_Chapter1_Title", "SOMETHING ELSE"),
        ("Lantern_Chapter1_Title", "THE CELLAR"),
        (
            "Lantern_Chapter2_Title",
            r#"\"WE DO NOT GO INTO THE ATTIC...\""#,
        ),
        ("Lantern_Chapter9a_Title", "THE END"),
    ],
    &[
        ("Lantern_Chapter1_Title", "ПОДВАЛ"),
        ("Lantern_Chapter2_Title", "«МЫ НЕ ПОДНИМАЕМСЯ НА ЧЕРДАК...»"),
    ],
];

/// A chapter without a map, and one whose file wants more than a chapter may.
const CHAPTERS: [(&str, &str); 5] = [
    ("1", "map cellar\r\n"),
    ("2", "playvideo_exitcommand intro map cellar;quit"),
    ("9", "map ../../secret\r\n"),
    ("9a", "exec evil\nmap CELLAR"),
    ("10", "map attic"),
];

const BACKGROUNDS: &str = r#""chapters" { 1 "background01" 2 "background01" 9a "background02" }"#;

/// What the screen shows behind the menu for the first chapters, in the middle of 4:3 and of wide
/// pictures, and behind the last ones.
pub const BEHIND: [[u8; 3]; 3] = [[200, 40, 40], [40, 200, 40], [40, 40, 200]];
pub const CHAPTER_PICTURE: [u8; 3] = [230, 230, 30];

const COMMANDS: &str = "\"blank\"\t\"====\"\n\"blank\"\t\"#Lantern_Title\"\n\"+jump\"\t\"#Valve_Jump\"\n\
                        \"+forward\"\t\"#Valve_Move_Forward\"\n\"toggleconsole\"\t\"#Lantern_Console\"\n";

pub const KEYS: &str = "unbindall\nbind \"w\" \"+forward\"\nbind \"s\" \"+back\"\nbind \"SPACE\" \"+jump\"\n\
                        bind \"PAUSE\" \"pause\"\nbind \"F6\" \"save quick\"\nbind \"F9\" \"load quick\"\nbind \"q\" \"lastinv\"\nmap attic\n";

/// Texts the way the game stores them.
pub fn texts(texts: &[(&str, &str)]) -> Vec<u8> {
    let mut text = "\u{feff}\"lang\"\r\n{\r\n\"Tokens\"\r\n{\r\n".to_owned();
    for (key, value) in texts {
        text += &format!("\"{key}\"\t\"{value}\"\r\n");
    }
    text += "}\r\n}\r\n";
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn picture(color: [u8; 3]) -> Vec<u8> {
    let [r, g, b] = color;
    TextureFile::paint(16, Encoding::Bgr888, |_, _| [r, g, b, 255]).encode()
}

/// Adds all of it to a game that was written before.
pub fn write(root: &Path) {
    let write = |name: &str, content: &[u8]| write_file(&root.join(GAME).join(name), content);
    write("resource/gamemenu.res", ENTRIES.as_bytes());
    for (language, own) in [
        ("english", ENGLISH),
        ("russian", RUSSIAN),
        ("japanese", JAPANESE),
    ] {
        write(&format!("resource/gameui_{language}.txt"), &texts(own));
        // Only the names of these files are looked at.
        write(&format!("resource/closecaption_{language}.dat"), b"");
    }
    for (language, own) in ["english", "russian"].iter().zip(TITLES) {
        write(&format!("resource/{GAME}_{language}.txt"), &texts(own));
    }
    for (number, text) in CHAPTERS {
        write(&format!("cfg/chapter{number}.cfg"), text.as_bytes());
    }
    write("scripts/chapterbackgrounds.txt", BACKGROUNDS.as_bytes());
    for (name, color) in ["background01", "background01_widescreen", "background02"]
        .iter()
        .zip(BEHIND)
    {
        write(&format!("materials/console/{name}.vtf"), &picture(color));
    }
    let own = picture(CHAPTER_PICTURE);
    write("materials/vgui/chapters/chapter1.vtf", &own);
    write("scripts/kb_act.lst", COMMANDS.as_bytes());
    write("cfg/config_default.cfg", KEYS.as_bytes());
    // Not one of the chapters: a game that this one stands on has more.
    write_file(&root.join("common/cfg/chapter7.cfg"), "map cellar");
    debug_assert_eq!(MAP, "cellar");
}
