//! The words of the menu. The game has nearly all of them, in many languages. What it lacks, and what
//! only this engine has to say, is here. Whole phrases are in our own words, and not those of the game.

use headwater_files::Game;
use headwater_hud::Texts;

use crate::ukrainian::TEXTS;

/// Key, English, Russian.
const OWN: [(&str, &str, &str); 131] = [
    (
        "GameUI_GameMenu_ResumeGame",
        "RESUME GAME",
        "ВОЗОБНОВИТЬ ИГРУ",
    ),
    ("GameUI_GameMenu_NewGame", "NEW GAME", "НОВАЯ ИГРА"),
    ("GameUI_GameMenu_LoadGame", "LOAD GAME", "ЗАГРУЗИТЬ ИГРУ"),
    ("GameUI_GameMenu_Options", "OPTIONS", "НАСТРОЙКИ"),
    (
        "GameUI_GameMenu_ReturnToMainMenu",
        "TO THE MAIN MENU",
        "В ГЛАВНОЕ МЕНЮ",
    ),
    ("GameUI_GameMenu_Quit", "QUIT", "ВЫХОД"),
    ("GameUI_Loading", "LOADING...", "ЗАГРУЗКА..."),
    ("GameUI_Yes", "Yes", "Да"),
    ("GameUI_No", "No", "Нет"),
    ("GameUI_Select", "Select", "Выбрать"),
    ("GameUI_Back", "Back", "Назад"),
    ("GameUI_QuitConfirmationTitle", "QUIT GAME", "ВЫХОД"),
    (
        "GameUI_QuitConfirmationText",
        "Close the game?",
        "Закрыть игру?",
    ),
    ("GameUI_DisplayMode", "Display mode", "Режим отображения"),
    ("GameUI_Fullscreen", "Full screen", "Полный экран"),
    ("GameUI_Windowed", "Windowed", "В окне"),
    ("GameUI_Resolution", "Resolution", "Разрешение"),
    ("GameUI_Gamma", "Brightness", "Яркость"),
    ("GameUI_FOV", "Field of view", "Поле зрения"),
    (
        "GameUI_SoundEffectVolume",
        "Sound volume",
        "Громкость звука",
    ),
    ("GameUI_MusicVolume", "Music volume", "Громкость музыки"),
    ("GameUI_CloseCaptions_Checkbox", "Subtitles", "Субтитры"),
    ("GameUI_MouseSensitivity", "Mouse speed", "Скорость мыши"),
    (
        "GameUI_Gamepad_JoystickSensitivity",
        "Gamepad speed",
        "Скорость геймпада",
    ),
    ("Headwater_Cross", "Cross", "Крест"),
    ("Headwater_Circle", "Circle", "Круг"),
    ("Headwater_Triangle", "Triangle", "Треугольник"),
    ("GameUI_ReverseMouse", "Reverse mouse", "Инверсия мыши"),
    ("Headwater_LiveMenu", "Live main menu", "Живой фон меню"),
    ("Headwater_Rays", "Ray tracing", "Трассировка лучей"),
    (
        "Headwater_RaysReflect",
        "Reflections only",
        "Только отражения",
    ),
    (
        "Headwater_RaysShade",
        "Reflections and shadows",
        "Отражения и тени",
    ),
    ("Headwater_RaysAll", "Everything", "Всё"),
    (
        "Headwater_RayLamps",
        "Ray-traced lamps on walls",
        "Тени ламп на стенах лучами",
    ),
    (
        "Headwater_RaysNow",
        "Preparing rays. The first time takes up to 10 seconds...",
        "Готовлю лучи. В первый раз это до 10 секунд...",
    ),
    (
        "Headwater_NoRays",
        "Not on this graphics card",
        "Видеокарта не умеет",
    ),
    ("GameUI_Enabled", "On", "Вкл."),
    ("GameUI_Disabled", "Off", "Выкл."),
    ("GameUI_Keyboard", "Keyboard", "Клавиатура"),
    ("GameUI_Difficulty", "Difficulty", "Сложность"),
    ("GameUI_SkillEasy", "Easy", "Лёгкая"),
    ("GameUI_SkillNormal", "Usual", "Обычная"),
    ("GameUI_SkillHard", "Hard", "Трудная"),
    (
        "GameUI_EasyDescription",
        "Enemies fall sooner, their blows are weak, and a near miss counts as a hit.",
        "Враги слабее и бьют легче, а близкий промах считается попаданием.",
    ),
    (
        "GameUI_NormalDescription",
        "Enemies and weapons are as the authors have made them.",
        "Враги и оружие такие, какими их задумали.",
    ),
    (
        "GameUI_HardDescription",
        "Enemies stand more and strike harder, and boxes hold fewer rounds.",
        "Враги крепче и бьют больнее, а патронов в коробках меньше.",
    ),
    (
        "GameUI_UseDefaults",
        "Use the usual keys",
        "Обычные клавиши",
    ),
    ("Valve_Move_Forward", "Forward", "Вперёд"),
    ("Valve_Move_Back", "Back", "Назад"),
    ("Valve_Move_Left", "Left", "Шаг влево"),
    ("Valve_Move_Right", "Right", "Шаг вправо"),
    ("Valve_Sprint", "Run", "Бег"),
    ("Valve_Jump", "Jump", "Прыжок"),
    ("Valve_Duck", "Crouch", "Присесть"),
    ("Valve_Primary_Attack", "Strike or shoot", "Огонь"),
    (
        "Valve_Secondary_Attack",
        "Second use of the weapon",
        "Второй огонь",
    ),
    ("Valve_Reload_Weapon", "Reload", "Перезарядить"),
    ("Valve_Use_Items", "Use", "Действие"),
    ("Valve_Weapon_Category_1", "Weapons 1", "1-е оружие"),
    ("Valve_Weapon_Category_2", "Weapons 2", "2-е оружие"),
    ("Valve_Weapon_Category_3", "Weapons 3", "3-е оружие"),
    ("Valve_Weapon_Category_4", "Weapons 4", "4-е оружие"),
    ("Valve_Weapon_Category_5", "Weapons 5", "5-е оружие"),
    ("Valve_Weapon_Category_6", "Weapons 6", "6-е оружие"),
    ("Valve_Next_Weapon", "Next weapon", "Следующее оружие"),
    ("Valve_Previous_Weapon", "Previous weapon", "Прошлое оружие"),
    ("Valve_Quick_Save", "Quick save", "Быстрое сохранение"),
    ("Valve_Quick_Load", "Quick load", "Быстрая загрузка"),
    ("HL2_Saved", "Saved...", "Сохранено..."),
    (
        "GameUI_NoSaveGamesToDisplay",
        "There are no saved games",
        "Сохранённых игр нет",
    ),
    (
        "GameUI_SaveGame_CorruptFile",
        "This save is damaged. The game cannot go on from it.",
        "Эта запись повреждена, загрузить её нельзя.",
    ),
    (
        "GameUI_ConfirmDeleteSaveGame_Title",
        "DELETE THE SAVED GAME?",
        "УДАЛИТЬ ЗАПИСЬ?",
    ),
    (
        "GameUI_ConfirmDeleteSaveGame_Info",
        "It cannot be brought back.",
        "Вернуть её будет нельзя.",
    ),
    ("GameUI_ConfirmDeleteSaveGame_OK", "Delete", "Удалить"),
    ("Headwater_Load", "Load", "Загрузить"),
    (
        "Headwater_BeginsAgain",
        "The game goes on from the beginning of this map, with what you had there.",
        "Игра продолжится с начала этой карты, с теми вещами, что были там.",
    ),
    (
        "Headwater_QuickSaved",
        "Saved. This save leads to the beginning of the map: the log tells why.",
        "Сохранено. Эта запись вернёт к началу карты: причина в журнале.",
    ),
    (
        "Headwater_EarlierSave",
        "That save led to death twice. This is the one before.",
        "Та запись дважды привела к смерти. Это предыдущая.",
    ),
    (
        "Headwater_BeginsAnew",
        "This save is from another version. The map begins anew, with what you had there.",
        "Запись от другой версии. Карта начата заново, с теми вещами, что были там.",
    ),
    (
        "Headwater_DamagedPart",
        "This save is damaged in part. The map begins anew, with what you had there.",
        "Запись частично повреждена. Карта начата заново, с теми вещами, что были там.",
    ),
    (
        "Headwater_HoldToSkip",
        "%+use%Hold to skip",
        "%+use%Удерживайте, чтобы пропустить",
    ),
    (
        "Headwater_NotNow",
        "One cannot save now",
        "Сейчас сохранить нельзя",
    ),
    (
        "Headwater_NotSaved",
        "Nothing is saved. The log tells why.",
        "Не сохранено. Причина в журнале.",
    ),
    ("Headwater_Entrance", "Entrance of the map", "Вход на карту"),
    ("Headwater_Played", "Played", "Сыграно"),
    ("Headwater_Hours", "h", "ч"),
    ("Headwater_Minutes", "min", "мин"),
    ("Headwater_Damaged", "Damaged", "Повреждена"),
    (
        "Headwater_NoSavedMap",
        "The game does not have this map",
        "Этой карты в игре нет",
    ),
    ("Headwater_Unknown", "Other save", "Другая запись"),
    ("Valve_Pause_Game", "Pause", "Пауза"),
    ("Headwater_Language", "Language", "Язык"),
    (
        "Headwater_CaptionLanguage",
        "Language of the subtitles",
        "Язык субтитров",
    ),
    ("Headwater_Change", "Change", "Изменить"),
    ("Headwater_Remove", "Remove", "Убрать"),
    ("Headwater_Cancel", "Cancel", "Отмена"),
    (
        "Headwater_PressKey",
        "Press the new key",
        "Нажмите новую клавишу",
    ),
    ("Headwater_NoKey", "none", "нет"),
    (
        "Headwater_Greys",
        "The left square is only just seen",
        "Левый квадрат едва виден",
    ),
    (
        "GameUI_NewGameWarning",
        "Do you want to begin a new game? What was not saved is lost.",
        "Начать новую игру? Несохранённое пропадёт.",
    ),
    (
        "GameUI_DisconnectConfirmationText",
        "Close this map and open the main menu?",
        "Закрыть карту и открыть главное меню?",
    ),
    ("Headwater_Chapter", "Chapter", "Глава"),
    ("Headwater_OtherGame", "OTHER GAME", "ДРУГАЯ ИГРА"),
    (
        "Headwater_NoMap",
        "The map of this chapter is missing",
        "Карты этой главы нет",
    ),
    (
        "Headwater_NoChapters",
        "This game has no maps",
        "В этой игре нет карт",
    ),
    (
        "Headwater_CannotOpen",
        "Cannot be opened. The log tells why",
        "Не открывается. Причина в журнале",
    ),
    ("Headwater_NoGame", "NO GAME IS FOUND", "ИГРА НЕ НАЙДЕНА"),
    (
        "Headwater_HowToGive",
        "Headwater needs a bought copy of Half-Life 2. Drop its folder into this window. Steam shows \
         it: right click on the game, Manage, Browse local files.\n\
         Or write the folder as game_folder and hl2 as game into this file and start again:",
        "Нужна купленная Half-Life 2. Перетащите её папку в это окно. Где она, покажет Steam: правой \
         кнопкой по игре, «Управление», «Просмотреть локальные файлы».\n\
         Или впишите папку как game_folder и hl2 как game в этот файл и запустите снова:",
    ),
    (
        "Headwater_NotAGame",
        "There is no game in this folder",
        "В этой папке нет игры",
    ),
    ("Headwater_LeftButton", "Left button", "Левая кнопка"),
    ("Headwater_RightButton", "Right button", "Правая кнопка"),
    ("Headwater_Keys", "Left, Right", "Влево, вправо"),
    ("Headwater_Enter", "Enter", "Enter"),
    ("Headwater_Escape", "Esc", "Esc"),
    ("Headwater_Delete", "Delete", "Delete"),
    (
        "Headwater_NotRemembered",
        "The settings cannot be written. The log tells why.",
        "Настройки не записываются. Причина в журнале.",
    ),
    ("Headwater_Report", "REPORT A PROBLEM", "СООБЩИТЬ ОБ ОШИБКЕ"),
    (
        "Headwater_ReportKey",
        "Report a problem",
        "Сообщить об ошибке",
    ),
    (
        "Headwater_ReportWhat",
        "A report is one file with a picture and a save of this moment, the log, your settings and what \
         computer you have. Your name is taken out of the paths in it.\n\
         Nothing is sent anywhere: you pass the file on yourself, to whoever gave you Headwater.",
        "Отчёт это один файл: снимок экрана, запись этого мига, журнал, настройки и сведения о \
         компьютере. Ваше имя из путей в нём убрано.\n\
         Никуда ничего не отправляется: файл вы пересылаете сами тому, кто дал вам Headwater.",
    ),
    (
        "Headwater_ReportCrash",
        "Last time Headwater ended unexpectedly. You can make a report of it: one file with the log of \
         that run, the last save, your settings and what computer you have.\n\
         Nothing is sent anywhere: you pass the file on yourself, to whoever gave you Headwater.",
        "В прошлый раз Headwater закрылся неожиданно. Об этом можно собрать отчёт: один файл с журналом \
         того запуска, последней записью, настройками и сведениями о компьютере.\n\
         Никуда ничего не отправляется: файл вы пересылаете сами тому, кто дал вам Headwater.",
    ),
    (
        "Headwater_ReportWords",
        "What went wrong? Write a few words or nothing:",
        "Что случилось? Напишите пару слов или ничего:",
    ),
    ("Headwater_SaveReport", "Save the report", "Сохранить отчёт"),
    (
        "Headwater_ReportSaved",
        "THE REPORT IS SAVED",
        "ОТЧЁТ СОХРАНЁН",
    ),
    (
        "Headwater_PassItOn",
        "Send this file to whoever gave you Headwater:",
        "Перешлите этот файл тому, кто дал вам Headwater:",
    ),
    (
        "Headwater_NoReport",
        "The report is not saved. The log tells why.",
        "Отчёт не сохранён. Причина в журнале.",
    ),
    ("Headwater_Done", "Done", "Готово"),
    (
        "Headwater_NoSound",
        "No sound output was found. Connect one and start Headwater again.",
        "Устройство звука не найдено. Подключите его и запустите Headwater снова.",
    ),
    (
        "Headwater_CannotGoOn",
        "Headwater cannot go on. Most often a new driver of the graphics card helps. The log tells more:",
        "Headwater не может работать дальше. Чаще всего помогает новый драйвер видеокарты. Подробности в \
         журнале:",
    ),
    (
        "Headwater_Crashed",
        "Headwater has stopped because of a mistake in the program.\n\n\
         Make a report of it? That is one file with the log, the last save and your settings. Nothing is \
         sent anywhere: you pass the file on yourself, to whoever gave you Headwater.",
        "Headwater остановился из-за ошибки в программе.\n\n\
         Собрать отчёт об этом? Это один файл с журналом, последней записью и настройками. Никуда ничего \
         не отправляется: файл вы пересылаете сами тому, кто дал вам Headwater.",
    ),
    ("Headwater_MakeReport", "Make a report", "Собрать отчёт"),
    ("Headwater_Close", "Close", "Закрыть"),
];

/// Whether the program has words of its own in a language of the game.
fn is_ours(language: &str) -> bool {
    ["english", "russian", "ukrainian"].contains(&language)
}

/// The text with this key that the program itself has, in this language or else in English.
pub fn own(key: &str, language: &str) -> Option<&'static str> {
    let is_it = |own: &str| own.eq_ignore_ascii_case(key);
    let (_, english, russian) = OWN.iter().find(|(own, ..)| is_it(own))?;
    let ukrainian = || TEXTS.iter().find(|(own, _)| is_it(own));
    Some(match language {
        "russian" => russian,
        "ukrainian" => ukrainian().map_or(english, |(_, text)| text),
        _ => english,
    })
}

#[derive(Default)]
pub struct Words {
    own: Texts,
    english: Texts,
    language: String,
    /// The name of the folder of the game.
    folder: String,
}

impl Words {
    pub fn load(game: &Game, language: &str) -> Self {
        let folder = game.folder().file_name();
        let folder = folder.map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        // Those of the game itself count more than those that it stands on.
        let files = ["gameui", "valve", "hl2", &folder[..]];
        let load = |language: &str| Texts::load(game, &files, &[language]);
        Self {
            own: load(language),
            english: load("english"),
            language: language.to_owned(),
            folder,
        }
    }

    /// The title of a chapter. The word before `_chapter` is another one in every game, and one can
    /// have those of others too: then its own ones count, even in English.
    pub fn chapter(&self, name: &str) -> Option<&str> {
        let end = format!("_chapter{}_title", name.to_ascii_lowercase());
        let own = format!("{}{end}", self.folder);
        let own = self.own.get(&own).or_else(|| self.english.get(&own));
        own.or_else(|| {
            let any = |texts: &Texts| {
                let titles = texts.all().filter(|(key, _)| key.ends_with(&end));
                titles.min().map(|(key, _)| key.to_owned())
            };
            let own = any(&self.own).and_then(|key| self.own.get(&key));
            own.or_else(|| self.english.get(&any(&self.english)?))
        })
    }

    /// The text with this key in the language of the user, or else in English.
    pub fn say<'a>(&'a self, key: &'a str) -> &'a str {
        let key = key.trim_start_matches('#');
        let text = self.own.get(key);
        let ours = || own(key, &self.language).filter(|_| is_ours(&self.language));
        let text = text.or_else(ours).or_else(|| self.english.get(key));
        text.or_else(|| own(key, "english")).unwrap_or(key)
    }

    /// The same for lines that have words of the game and of the program: all of them are in the language of
    /// the user, or all in English if the program does not know that.
    pub fn say_alike<'a>(&'a self, key: &'a str) -> &'a str {
        if is_ours(&self.language) || self.language.is_empty() {
            return self.say(key);
        }
        let text = self.english.get(key);
        text.or_else(|| own(key, "english")).unwrap_or(key)
    }
}

#[cfg(test)]
mod tests {
    use headwater_hud::Pages;
    use headwater_test_game::{GAME, temporary, write_file};

    use super::*;

    #[test]
    fn everything_can_be_said_and_shown_in_ukrainian() {
        let pages = Pages::new(&Game::default());
        for (key, english, _) in OWN {
            let (_, text) = TEXTS.iter().find(|(own, _)| *own == key).expect(key);
            assert!(pages.can_show(text), "{text}");
            assert_eq!(
                text.matches('\n').count(),
                english.matches('\n').count(),
                "{key}"
            );
        }
        assert_eq!(TEXTS.len(), OWN.len());
    }

    /// The hints below a window have words of the game and of the program.
    #[test]
    fn a_line_is_never_in_two_languages() {
        let dir = temporary();
        let text = |select: &str| {
            format!("\"lang\" {{ \"Tokens\" {{ \"GameUI_Select\" \"{select}\" }} }}")
        };
        for (language, select) in [
            ("english", "Select"),
            ("finnish", "Valitse"),
            ("ukrainian", "Обрати"),
        ] {
            let file = format!("resource/gameui_{language}.txt");
            write_file(&dir.path().join(GAME).join(file), text(select));
        }
        let game = Game::open(dir.path(), GAME).unwrap();
        let hint = |language: &str| {
            let words = Words::load(&game, language);
            let say = |key| words.say_alike(key).to_owned();
            (say("Headwater_LeftButton"), say("GameUI_Select"))
        };
        let alike = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(hint("finnish"), alike("Left button", "Select"));
        assert_eq!(hint("ukrainian"), alike("Ліва кнопка", "Обрати"));
        assert_eq!(hint("english"), alike("Left button", "Select"));
        // Alone the word of the game counts.
        assert_eq!(
            Words::load(&game, "finnish").say("GameUI_Select"),
            "Valitse"
        );
    }
}
