# Замеры в Half-Life 2: что сделать владельцу

Нужны две вещи из купленной игры: числа движения игрока и шесть эталонных кадров `d1_trainstation_01`. По числам
настраивается ходьба в Headwater, с кадрами сравнивается картинка. Займёт примерно 30 минут, больше всего уходит на
кадры. Почти всё делает игра сама: ты встаёшь на нужное место и нажимаешь клавишу.

**Мало времени: делай раздел «Самое важное».** Он собран из всех списков замеров проекта и сам отсылает к нужным этапам.

**Среди этапов ниже самое полезное тоже идёт первым.** Можно остановиться после любого этапа: сделанное не пропадёт. Переходи сразу к
разделу «Закончить».

| Этап | Что даёт | Минуты |
|---|---|---|
| 0. Подготовка | копии настроек и сохранений, готовые файлы команд | 5 |
| 1. Бег и прыжки | все скорости, разгон, остановка, прыжок, управление в воздухе | 5 |
| 2. Шесть кадров | эталон для сравнения картинки | 8 |
| 3. Размеры игрока | высота глаз, рост, ширина | 5 |
| 4. Ступени | на какую высоту игрок поднимается сам | 3 |
| 5. Склоны | на каком склоне игрок ещё стоит | 3 |
| 5а. Вода | скорость плавания, на какой край можно вылезти | 5 |
| 6. Закончить | вернуть всё как было, собрать архив | 2 |

Минуты прикинуты, а не проверены: этот порядок ещё никто не проходил на настоящей игре. Команды взяты из открытых
руководств, список с источниками в конце. Что подтвердить не удалось, помечено словом **не проверено**.

## Самое важное

Семнадцать замеров из всех списков `docs/`, самый важный первым: от первых игра меняется сильнее всего. Программировать
не нужно. Можно остановиться после любого. **Первые пять вместе с подготовкой и концом займут полчаса.** Минуты прикинуты,
сам порядок **никто ещё не проходил**.

**Перед началом:** раздел 0 целиком, в игре `exec hw_on`. **После:** раздел 6. Слова `hw_…` набираются в консоли (`~`), потом
её надо закрыть. «Записать» значит на бумаге или в заметках: номер замера и числа. Остальное игра пишет сама.

| Клавиша | Что делает |
|---|---|
| Y | три секунды держит огонь |
| U | три секунды очень быстро щёлкает огонь |
| T | поднимает и роняет: 200, 300, 400, 500, 600 единиц, каждый раз следующая высота |
| O | пять секунд записывает, где ты |
| X | отметка «я стою здесь» |
| V | снимок экрана |
| F7, F8 | аптечка, батарея костюма |

- Оружие выбирай **колесом мыши**: цифры заняты отметками раздела 0.4.
- **F2 нажимай только там, где сказано.** Она делает неуязвимым и усыпляет врагов: боли и боя не увидишь.
- Где написано «видео», включи запись экрана, 60 кадров в секунду. Нет её, сними телефоном.

### Сначала, одна минута

**0. Рост глаз.** От этого числа зависит весь вид, прицел и лазы. Раздел 0 для него не нужен, хватит консоли.

- Набрать в консоли: `map d1_trainstation_02`. Дождись, пока появится площадка. **Никуда не иди и не прыгай**, игрок стоит на полу, чья высота известна: ровно -64.
- Снова консоль: `getpos`. Появится строка `setpos X Y Z;setang …`. **Записать третье число, Z.**
- Набрать `+duck`, подождать секунду, `getpos`, **записать Z**, потом `-duck`.
- Что это значит: стоя **0** это глаза на 64, **-4** это 60. Присев: прибавь 64, выйдет высота глаз присевшего.

### Первые пять

**1. Бег и прыжок, 5 минут.** Это чувствуется каждую секунду игры.

- Набрать: `hw_1`.
- Сделать: раздел 1. Коротко: **F2**, ровное место, **F3**, потом **F4** и три с половиной минуты ничего не трогать.
- Записать: какая по счёту запись F4 хорошая.

**2. Пистолет и автомат, 5 минут.** Как часто стреляют и куда попадают.

- Набрать: `hw_range`. Подожди, пока в руках появится оружие, набери `hw_wall`. Ты в 512 единицах от стены, лицом к ней. **F2 не нажимать.**
- Сделать с пистолетом: полный магазин, **Y**; перезарядить, **U**; перезарядить. Потом целься в чистое место стены: десять
  выстрелов, между ними по две секунды, **V**. В другое чистое место: десять как можно быстрее, **V**.
- С автоматом: полный магазин, **Y**. Потом один магазин целиком в чистое место, **V**.
- Записать: сколько патронов было и стало после каждого **Y** и **U**; какой снимок чей.

**3. Падение, 3 минуты.** С какой высоты больно и с какой смерть.

- Набрать: ничего, если ты ещё на той же карте; иначе `hw_range`, потом `hw_wall`. **F2 не нажимать.**
- Сделать: здоровье 100, нажать **T**, не двигаться, дождаться пола. Потом **F7**, пока здоровье снова не станет 100, и ни разу
  больше: лишняя аптечка останется на полу и вылечит в следующий раз. И так пять раз.
- Записать: здоровье и заряд костюма после каждой высоты. Погиб: так и запиши, набери `hw_range`, `hw_wall` и жми **T** дальше.

**4. Полицейский, 5 минут.** Насколько опасен самый частый враг первых глав. Лучше с видео.

- Набрать: `hw_cop`, потом `hw_cop1000`. Он впереди, в 1000 единицах. **F2 не нажимать.**
- Сделать: стоять десять секунд и не стрелять. То же с `hw_cop600` и `hw_cop300`, каждый раз сначала `hw_cop`: здоровье и
  полицейский станут как новые. Останется время, повтори всё ещё раз.
- Записать: через сколько секунд первый выстрел, здоровье в конце десяти секунд.

**5. Катер, 5 минут.** На нём девять карт подряд.

- Набрать: `hw_boat`, закрыть консоль, **F2**. Катер рядом, «действие» (E) сажает в него.
- Доехать: из ангара на юг, потом на запад, до прямого канала. Там первое число в строке `pos` наверху около 8300, второе
  около 8000. Канал тянется на юг, второе число убывает.
- Сделать: встать носом на юг, остановиться. **O** и сразу «вперёд», держать, не поворачивать. Потом на полном ходу **O** и всё
  отпустить. Потом на полном ходу **O** и «назад». Каждое по два раза. Вернись в широкое место на севере канала,
  разгонись, **O**, «вперёд» и «влево», тоже дважды.
- Записать: порядок, в каком делал; где задел стену.

### Остальные двенадцать

Строки 7, 8, 9 и 12 снимаются на той же карте, что 2 и 3: их удобно сделать сразу.

| № | Что и зачем | Набрать | Сделать | Записать | Минуты |
|---|---|---|---|---|---|
| 6 | **Плавание**: скорость и на какой берег можно вылезти | раздел 5а, шаги 1–5 | что там сказано; потом ещё раз `exec hw_on`: этап занимает клавиши O и U | ничего | 5 |
| 7 | **Гравипушка, дальность**: откуда берёт и толкает | `hw_range`, `hw_box`, без F2 | Перед тобой ящики. Вытащи пластмассовый второй клавишей на пустое место, отпусти. Встань вплотную, **X**. Отходи по шагу и жми вторую клавишу. Где ящик последний раз прыгнул в руки, **X**; где последний раз хоть дёрнулся, **X**. Так же первой клавишей: где последний раз толкнула, **X**. По улице не ходи дальше числа -9300 в `pos`: там начинается бой | сколько раз нажал X и что было на каждом; берётся ли мусорный бак (450 кг) | 4 |
| 8 | **Гравипушка, бросок**: как быстро летит лёгкое и тяжёлое | там же; `host_timescale 0.2`, в конце `host_timescale 1` | Видео. Возьми вещь, набери `hw_wall`, если она осталась в руках, иначе дойди туда сам; брось в стену первой клавишей. Молочный пакет (1 кг), картонная коробка (5), пластмассовый ящик (10), деревянный (30) | порядок вещей; что сломалось | 5 |
| 9 | **Запас бега**: на сколько хватает Shift | там же, без F2 | Секундомер. Бегай с Shift кругами, пока полоса не кончится; стой, пока не наполнится. То же с фонарём (F), стоя | четыре числа в секундах | 2 |
| 10 | **Ступени**: на что игрок поднимается без прыжка | `hw_1`, F2 | раздел 4, клавиши 7, 8, 9 | ничего | 3 |
| 11 | **Зомби и костюм**: сила удара и сколько берёт на себя заряд | `hw_zombie`, потом `hw_zombie300`, без F2 | Видео. Дай ударить один раз, отойди, запиши. **F7** до 100, **F8** до заряда 100, ещё удар. Потом убей другого: `hw_zombie` снова, считай пули из пистолета в тело | здоровье и заряд до и после каждого удара; сколько пуль | 5 |
| 12 | **Дробовик, AR2, .357**: темп и разброс | `hw_range`, `hw_wall` | Каждым: полный магазин, **Y**, запиши. Потом в чистое место: дробовиком один выстрел первой клавишей и **V**, рядом один второй и **V**; из AR2 весь магазин и **V**; из .357 три подряд и **V** | патроны до и после; какой снимок чей | 5 |
| 13 | **Солдат Альянса**: самый частый враг второй половины игры | `hw_soldier`, потом `hw_soldier900`, `600`, `300`, как в № 4 | Видео. Стоять десять секунд. Потом ещё раз с 600: стрелять в грудь из пистолета, если он есть | первый выстрел, здоровье в конце; бросил ли гранату | 5 |
| 14 | **Склоны**: где игрок стоит, а где сползает | `hw_3`, F2 | раздел 5, клавиши 0 и K | ничего | 3 |
| 15 | **Багги**: разгон, предел, тормоз | та же карта, что в № 14; `setpos -7040 -13856 1100` ставит рядом с машиной | Выезжай на прямую дорогу у (-6900, -11 000). Стой, **O** и «вперёд». То же с Shift. На ходу **O** и отпустить. На ходу **O** и пробел | порядок, в каком делал | 5 |
| 16 | **Фара багги**: есть ли она, куда светит | `hw_3`, F2; машина стоит рядом, в туннеле. Делай до № 15 | Сядь, никуда не езжай, смотри вперёд: **V**; клавиша фонарика (F), **V**. Развернись носом в тёмный конец туннеля и повтори оба снимка. Потом подъезжай к стене туннеля носом, встань в одном-двух корпусах от неё: **V** с фарой | включилось ли что-нибудь и был ли звук; какой снимок с фарой; тратится ли заряд фонарика | 3 |
| 17 | **Вступление с G-Man**: как смешаны две картинки, как сильно светят лампы | `hw_2` | Видео с самого начала, пока поезд не остановится; ничего не нажимать | ничего | 3 |

**Не проверено:** `give item_healthkit` и `give item_battery` (клавиши F7, F8), кончится ли падение болью после `setpos`, станут ли
враги драться сразу после переноса. Не сработало: запиши «№ такой-то не вышло» и иди дальше.

**Откуда это.** Числа мест сняты с карт: стена `d3_c17_02` ровно в 512 единицах, над этим местом не меньше 1400 пустых; полицейский #915 `stairscop`,
солдат #583 и зомби #1218 стоят одни и видны с названных точек; прямая на `d1_canals_11` 3400 единиц, широкое место около 1900. Замеры взяты из списков:

| № | Подробно |
|---|---|
| 1, 6, 10, 14 | этот документ, разделы 1, 5а, 4, 5 |
| 2, 3, 7, 8, 12 | `weapons.md`, 8.2: № 2 и 3, 4, 12, 13, 15 и 17 |
| 4, 11, 13 | `enemies.md`: 10, № 1 и 2; 14.5, № 15; костюм в `weapons.md`, 8.2, № 5 |
| 5, 15, 16 | `vehicles.md`: 12, № 1–3; 15.12, № 1; 15.9 |
| 17 | `opening.md`, 8 |
| 9 | `hud.md`, 7, № 2 |

## 0. Подготовка

### 0.1. В Steam

1. Закрой игру.
2. Правый щелчок по Half-Life 2 → «Свойства».
3. На вкладке «Общие» выключи Steam Cloud для этой игры. Так пробные настройки не попадут в облако. В конце включишь.
4. Там же запиши, что стоит в «Параметрах запуска», и временно поставь:

   ```text
   -novid -console -condebug
   ```

   Это: без заставки, с консолью, с запасным журналом.
5. На вкладке «Бета-версии» должно быть «Нет»: нужна текущая версия, а не `steam_legacy`.
6. Если в «Совместимости» принудительно включён Proton, напиши об этом вместе с результатами. Менять не надо.

### 0.2. Один скрипт

Он копирует настройки и сохранения в `~/headwater-measure/backup` и кладёт в папку игры пять маленьких файлов `hw_*.cfg`.
Файлов игры и сохранений он не меняет.

Открой терминал, набери `bash` и нажми Enter. Затем вставь блок целиком:

```sh
mkdir -p ~/headwater-measure
cat > ~/headwater-measure/hw.sh <<'HW_SCRIPT'
#!/bin/bash
# Usage: hw.sh install | finish
# Paths: change these two lines if Steam or the game is installed elsewhere.
STEAM="$HOME/.local/share/Steam"
HL2="$STEAM/steamapps/common/Half-Life 2"

OUT="$HOME/headwater-measure"
BACKUP="$OUT/backup"
RESULTS="$OUT/results"
stop() { echo "СТОП: $*"; exit 1; }

install() {
  [ -d "$HL2/hl2" ] || stop "игра не найдена: $HL2. Исправь STEAM и HL2 в начале $OUT/hw.sh"
  if [ -d "$BACKUP" ]; then
    echo "Копия уже есть, оставляю её: $BACKUP"
  else
    [ ! -e "$BACKUP.new" ] || stop "осталась недоделанная копия $BACKUP.new. Удали её и повтори"
    mkdir -p "$BACKUP.new/userdata" || stop "не могу создать $BACKUP.new"
    local d s u
    for d in hl2 hl2_complete; do
      mkdir -p "$BACKUP.new/$d/cfg" || stop "копия не удалась"
      if [ -f "$HL2/$d/cfg/config.cfg" ]; then
        cp -a "$HL2/$d/cfg/config.cfg" "$BACKUP.new/$d/cfg/" || stop "копия не удалась"
      fi
      for s in "$HL2/$d"/[Ss][Aa][Vv][Ee]; do
        if [ -d "$s" ]; then cp -a "$s" "$BACKUP.new/$d/" || stop "копия не удалась"; fi
      done
    done
    for u in "$STEAM"/userdata/*/220; do
      [ -d "$u" ] || continue
      d="$(basename "$(dirname "$u")")"
      mkdir -p "$BACKUP.new/userdata/$d" && cp -a "$u" "$BACKUP.new/userdata/$d/" || stop "копия не удалась"
    done
    [ -n "$(find "$BACKUP.new" -name config.cfg)" ] || stop "config.cfg не найден. Запусти игру один раз, закрой и повтори"
    mv "$BACKUP.new" "$BACKUP" && touch "$OUT/started" || stop "копия не удалась"
  fi
  for d in hl2 hl2_complete; do
    [ -d "$HL2/$d" ] || continue
    mkdir -p "$HL2/$d/cfg" && write_configs "$HL2/$d/cfg" || stop "не могу записать файлы в $HL2/$d/cfg"
  done
  echo "ГОТОВО. Копия: $BACKUP. Теперь запускай игру."
}

write_configs() {
  cat > "$1/hw_on.cfg" <<'CFG' || return 1
// Headwater: settings, shortcuts and keys for one session.
sv_cheats 1
save_disable 1
sv_autosave 0
developer 0
con_drawnotify 0
fps_max 67
fov_desired 75
mat_hdr_level 0

// Stages: each one has its own log.
alias hw_1 "con_logfile hw_log_1.txt; map d1_trainstation_02"
alias hw_2 "con_logfile hw_log_2.txt; map d1_trainstation_01"
alias hw_3 "con_logfile hw_log_3.txt; map d2_coast_03"

// One sample of the position per frame.
alias hw_s "getpos; wait 1"
alias hw_s5 "hw_s; hw_s; hw_s; hw_s; hw_s"
alias hw_s25 "hw_s5; hw_s5; hw_s5; hw_s5; hw_s5"
alias hw_s50 "hw_s25; hw_s25"
alias hw_s100 "hw_s50; hw_s50"

// Walk forward, stop, walk back, stop.
alias hw_go "echo HW press; +forward; hw_s100; hw_s25; echo HW release; -forward; hw_s50; hw_s25"
alias hw_ret "echo HW back press; +back; hw_s100; hw_s25; echo HW back release; -back; hw_s50; hw_s25"
alias hw_lap "hw_go; hw_ret"
alias hw_laps "hw_lap; hw_lap; hw_lap"
alias hw_home "echo HW return; +back; hw_s100; hw_s50; -back; hw_s50"

// A picture of the speed the game itself shows.
alias hw_vel_a "echo HW speed picture; +forward; hw_s100"
alias hw_vel_b "hw_s25; -forward; hw_s50; echo HW return; +back; hw_s100; hw_s25; -back; hw_s50"

// Crouching and jumping.
alias hw_sit "echo HW duck press; +duck; hw_s50; hw_s25; echo HW duck release; -duck; hw_s50; hw_s25"
alias hw_hop "echo HW jump; +jump; hw_s5; -jump; hw_s50; hw_s25"
alias hw_long "echo HW press; +forward; hw_s50; hw_s25; hw_hop; echo HW release; -forward; hw_s50; hw_home"

// Steering in the air.
alias hw_run75 "echo HW press; +forward; hw_s50; hw_s25"
alias hw_up "echo HW jump; +jump; hw_s5; -jump"
alias hw_air1 "hw_up; echo HW air forward; +forward; hw_s50; -forward; hw_s50"
alias hw_air2 "hw_run75; hw_up; echo HW air right; -forward; +moveright; hw_s50; -moveright; hw_s50; hw_home"
alias hw_air3 "hw_run75; hw_up; echo HW air back; -forward; +back; hw_s50; -back; hw_s50; hw_home"

// Head against the ceiling, with low gravity so that a jump reaches it.
alias hw_bump "sv_gravity 100; echo HW bump; +jump; hw_s5; -jump; hw_s100; hw_s50; sv_gravity 600; hw_s100"

// Pictures: 1 to 6 in turn.
alias hw_hide "cl_drawhud 0; r_drawviewmodel 0; crosshair 0; hud_quickinfo 0; cl_showpos 0; cl_showfps 0; wait 10"
alias hw_show "cl_drawhud 1; r_drawviewmodel 1; crosshair 1; cl_showpos 1"
alias hw_snap "getpos; wait 10; screenshot; wait 10; getpos; echo HW photo end; hw_show"
alias hw_shot1 "hw_hide; echo HW photo 1; jpeg hw_photo1 100; hw_snap; alias hw_shot hw_shot2"
alias hw_shot2 "hw_hide; echo HW photo 2; jpeg hw_photo2 100; hw_snap; alias hw_shot hw_shot3"
alias hw_shot3 "hw_hide; echo HW photo 3; jpeg hw_photo3 100; hw_snap; alias hw_shot hw_shot4"
alias hw_shot4 "hw_hide; echo HW photo 4; jpeg hw_photo4 100; hw_snap; alias hw_shot hw_shot5"
alias hw_shot5 "hw_hide; echo HW photo 5; jpeg hw_photo5 100; hw_snap; alias hw_shot hw_shot6"
alias hw_shot6 "hw_hide; echo HW photo 6; jpeg hw_photo6 100; hw_snap; alias hw_shot hw_shots_done; hw_shots_done"
alias hw_shots_done "echo HW all six photos are taken; showconsole"
alias hw_shot hw_shot1

// Switches: slow flight, fast time.
alias hw_fly hw_fly_slow
alias hw_fly_slow "sv_noclipspeed 0.1; alias hw_fly hw_fly_norm"
alias hw_fly_norm "sv_noclipspeed 5; alias hw_fly hw_fly_slow"
alias hw_time hw_time_fast
alias hw_time_fast "host_timescale 10; alias hw_time hw_time_norm"
alias hw_time_norm "host_timescale 1; alias hw_time hw_time_fast"

// Keys.
bind F2 "exec hw_prep"
bind F3 "exec hw_try"
bind F4 "exec hw_run"
bind h "exec hw_head"
bind j "hw_shot"
bind n "noclip"
bind b "hw_fly"
bind i "+moveup"
bind m "+movedown"
bind l "hw_time"
bind 1 "echo HW floor; getpos"
bind 2 "echo HW ceiling; getpos"
bind 3 "echo HW wall A touch; getpos"
bind 4 "echo HW wall B touch; getpos"
bind 5 "echo HW wall A plane; getpos"
bind 6 "echo HW wall B plane; getpos"
bind 7 "echo HW step before; getpos"
bind 8 "echo HW step climbed; getpos"
bind 9 "echo HW step only with jump; getpos"
bind 0 "echo HW slope stand; getpos"
bind k "echo HW slope slide; hw_s100; hw_s50; echo HW slope slide end"

// The section "Самое важное": places, each with its own log.
alias hw_range "con_logfile hw_log_5.txt; cl_showpos 1; map d3_c17_02"
alias hw_wall "setpos -9660 -5569 6; setang 0 270 0"
alias hw_box "setpos -9934 -5750 6; setang 0 270 0"
alias hw_cop "con_logfile hw_log_6.txt; map d1_canals_01"
alias hw_cop1000 "echo HW cop 1000; setpos -1164 -7017 645; setang 0 10 0"
alias hw_cop600 "echo HW cop 600; setpos -770 -6948 645; setang 0 10 0"
alias hw_cop300 "echo HW cop 300; setpos -461 -6946 645; setang 0 20 0"
alias hw_boat "con_logfile hw_log_7.txt; map d1_canals_11"
alias hw_zombie "con_logfile hw_log_8.txt; map d2_coast_09"
alias hw_zombie300 "echo HW zombie 300; setpos -14028 8266 579; setang 0 300 0"
alias hw_soldier "con_logfile hw_log_9.txt; map d3_c17_12b"
alias hw_soldier900 "echo HW soldier 900; setpos -6875 -824 -197; setang 0 0 0"
alias hw_soldier600 "echo HW soldier 600; setpos -6575 -824 -197; setang 0 0 0"
alias hw_soldier300 "echo HW soldier 300; setpos -6271 -876 -197; setang 0 10 0"

// Fire for 200 steps, 3 seconds of the game: held, then clicked every 4 steps.
alias hw_hold "echo HW fire held; host_framerate 66.6667; +attack; hw_s100; hw_s100; -attack; host_framerate 0; echo HW fire end"
alias hw_tap "+attack; hw_s; hw_s; -attack; hw_s; hw_s"
alias hw_tap5 "hw_tap; hw_tap; hw_tap; hw_tap; hw_tap"
alias hw_tap25 "hw_tap5; hw_tap5; hw_tap5; hw_tap5; hw_tap5"
alias hw_click "echo HW fire clicked; host_framerate 66.6667; hw_tap25; hw_tap25; host_framerate 0; echo HW fire end"

// Falls in front of the wall, the floor is at -64.
alias hw_down "host_framerate 66.6667; hw_s100; hw_s50; host_framerate 0; echo HW fall end"
alias hw_fall200 "echo HW fall 200; setpos -9660 -5569 136; hw_down; alias hw_fall hw_fall300"
alias hw_fall300 "echo HW fall 300; setpos -9660 -5569 236; hw_down; alias hw_fall hw_fall400"
alias hw_fall400 "echo HW fall 400; setpos -9660 -5569 336; hw_down; alias hw_fall hw_fall500"
alias hw_fall500 "echo HW fall 500; setpos -9660 -5569 436; hw_down; alias hw_fall hw_fall600"
alias hw_fall600 "echo HW fall 600; setpos -9660 -5569 536; hw_down; alias hw_fall hw_fall200"
alias hw_fall hw_fall200

bind y "hw_hold"
bind u "hw_click"
bind t "hw_fall"
bind o "echo HW record; hw_s100; hw_s100; hw_s100; hw_s50; echo HW record end"
bind x "echo HW mark; getpos"
bind v "echo HW picture; getpos; screenshot"
bind F7 "give item_healthkit"
bind F8 "give item_battery"
echo HW READY
CFG
  cat > "$1/hw_prep.cfg" <<'CFG' || return 1
// Headwater: run once after a map has loaded. Prints the settings into the log.
sv_cheats 1
god
notarget
ai_disable
sv_infinite_aux_power 1
r_portalsopenall 1
smoothstairs 0
cl_showpos 1
echo HW settings
sv_gravity
hl2_walkspeed
hl2_normspeed
hl2_sprintspeed
cl_forwardspeed
cl_backspeed
cl_sidespeed
sv_friction
sv_accelerate
sv_airaccelerate
fov_desired
mat_hdr_level
mat_hdr_enabled
mat_antialias
mat_forceaniso
mat_picmip
echo HW settings end
CFG
  cat > "$1/hw_try.cfg" <<'CFG' || return 1
// Headwater: short check that waiting, moving and logging work.
host_framerate 66.6667
echo HW try
hw_hop
hw_lap
host_framerate 0
echo HW TRY DONE
showconsole
CFG
  cat > "$1/hw_run.cfg" <<'CFG' || return 1
// Headwater: speeds, stopping, crouching, jumps, steering in the air.
host_framerate 66.6667
echo HW normal without suit
hw_laps
echo HW sprint without suit
+speed
hw_laps
-speed
give item_suit
hw_s50
echo HW normal
hw_laps
echo HW sprint
+speed
hw_laps
-speed
echo HW walk
+walk
hw_laps
-walk
echo HW duck in place
hw_sit
hw_sit
hw_sit
echo HW crouched walk
+duck
hw_s50
hw_laps
-duck
hw_s50
echo HW jump in place
hw_hop
hw_hop
hw_hop
echo HW jump normal
hw_long
hw_long
hw_long
echo HW jump sprint
+speed
hw_long
hw_long
hw_long
-speed
echo HW air control
hw_air1
hw_air1
hw_air1
hw_air2
hw_air2
hw_air2
hw_air3
hw_air3
hw_air3
hw_vel_a
jpeg hw_speed_normal 90
hw_vel_b
+speed
hw_vel_a
jpeg hw_speed_sprint 90
hw_vel_b
-speed
host_framerate 0
echo HW RUN DONE
showconsole
CFG
  cat > "$1/hw_head.cfg" <<'CFG' || return 1
// Headwater: height of the body, standing and crouched.
host_framerate 66.6667
echo HW head standing
hw_s25
hw_bump
hw_bump
hw_bump
echo HW head crouched
+duck
hw_s50
hw_bump
hw_bump
hw_bump
-duck
hw_s50
sv_gravity 600
host_framerate 0
echo HW HEAD DONE
showconsole
CFG
  cat > "$1/hw_off.cfg" <<'CFG' || return 1
// Headwater: back to normal play. The keys come back when hw.sh finish restores config.cfg.
con_logfile ""
host_framerate 0
host_timescale 1
fps_max 300
sv_gravity 600
sv_noclipspeed 5
sv_infinite_aux_power 0
r_portalsopenall 0
smoothstairs 1
cl_showpos 0
cl_drawhud 1
r_drawviewmodel 1
crosshair 1
con_drawnotify 1
sv_autosave 1
save_disable 0
sv_cheats 0
echo HW OFF
CFG
}

finish() {
  [ -d "$BACKUP" ] || stop "нет копии $BACKUP, возвращать нечего"
  read -r -p "Игра закрыта? Напиши да: " answer
  [ "$answer" = "да" ] || stop "сначала закрой игру: при выходе она сама перезаписывает настройки"
  local d f s to n stamp done_dir
  stamp="$(date +%Y%m%d-%H%M%S)"
  done_dir="$OUT/done-$stamp"
  mkdir -p "$RESULTS" "$OUT/private" || stop "не могу создать $RESULTS"

  # Logs may hold account details: only our own lines go into the results.
  while IFS= read -r -d '' f; do mv -n "$f" "$OUT/private/"; done \
    < <(find "$HL2" -type f \( -name 'hw_log_*' -o -name console.log \) -newer "$OUT/started" -print0)
  if [ -z "$(find "$OUT/private" -name 'hw_log_*')" ]; then
    [ ! -f "$OUT/private/console.log" ] || cp "$OUT/private/console.log" "$OUT/private/hw_log_all.txt"
  fi
  for f in "$OUT"/private/hw_log_*; do
    [ -f "$f" ] || continue
    grep -aE 'setpos|HW |^"[a-z0-9_]+" = |HDR' "$f" > "$RESULTS/$(basename "$f")"
    n="$(grep -ac setpos "$RESULTS/$(basename "$f")")"
    echo "$(basename "$f"): точек $n"
  done
  while IFS= read -r -d '' f; do mv -n "$f" "$RESULTS/"; done \
    < <(find "$HL2" -type f \( -name 'hw_photo*' -o -name 'hw_speed*' -o -name '*.tga' \) -not -ipath '*/save/*' -newer "$OUT/started" -print0)
  grep -h '"buildid"' "$STEAM/steamapps/appmanifest_220.acf" > "$RESULTS/build.txt" 2>/dev/null

  for d in hl2 hl2_complete; do
    if [ -f "$BACKUP/$d/cfg/config.cfg" ]; then
      cp -a "$BACKUP/$d/cfg/config.cfg" "$HL2/$d/cfg/config.cfg" || stop "настройки $d не вернулись"
    fi
    for f in on prep try run head off; do rm -f "$HL2/$d/cfg/hw_$f.cfg"; done
    for s in "$BACKUP/$d"/[Ss][Aa][Vv][Ee]; do
      [ -d "$s" ] || continue
      if diff -rq "$s" "$HL2/$d/$(basename "$s")"; then echo "Сохранения $d: не изменились"
      else echo "ВНИМАНИЕ: сохранения $d отличаются от копии в $done_dir/backup/$d. Я их не трогал"; fi
    done
  done
  while IFS= read -r -d '' f; do
    to="$STEAM/userdata/${f#"$BACKUP/userdata/"}"
    [ ! -f "$to" ] || cp -a "$f" "$to" || stop "не вернулся $to"
  done < <(find "$BACKUP/userdata" -name config.cfg -print0)

  tar -C "$OUT" -czf "$OUT/headwater-results-$stamp.tar.gz" results || stop "архив не собрался"
  # The next session must start with a fresh copy, so this one steps aside.
  mkdir "$done_dir" && mv "$BACKUP" "$RESULTS" "$OUT/private" "$done_dir/" || stop "не могу убрать в $done_dir"
  echo "ГОТОВО. Настройки возвращены, копия осталась в $done_dir/backup"
  echo "Отправь: $OUT/headwater-results-$stamp.tar.gz"
}

case "$1" in
  install) install ;;
  finish) finish ;;
  *) echo "hw.sh install | finish" ;;
esac
HW_SCRIPT
bash ~/headwater-measure/hw.sh install
```

В конце должно появиться «ГОТОВО». Если написано «СТОП», причина стоит рядом. Если Steam лежит в другом месте, открой
`~/headwater-measure/hw.sh` в текстовом редакторе, поправь две строки в начале и повтори последнюю команду. Место игры
показывает Steam: правый щелчок по игре → «Управление» → «Просмотреть локальные файлы».

### 0.3. В игре, один раз

1. Запусти игру. «Настройки» → «Клавиатура» → «Дополнительно» → включи консоль разработчика.
2. «Настройки» → «Видео». Сфотографируй экран телефоном: по снимку вернёшь прежнее, и он же покажет условия съёмки.
3. Поставь 1920×1080, полный экран, HDR выключен, поле зрения 75. Остальное не меняй.
4. Открой консоль клавишей `~` (в русской раскладке `ё`) и набери:

   ```text
   exec hw_on
   ```

   В конце должно появиться `HW READY`. Если написано, что файл не найден, остановись и напиши об этом.

`exec hw_on` нужно набирать после каждого запуска игры. Пока консоль открыта, игра может стоять на паузе, поэтому перед
нажатием клавиш закрывай её той же `~`.

### 0.4. Клавиши на время замеров

| Клавиша | Что делает |
|---|---|
| F2 | подготовить карту: неуязвимость, спокойные враги. **Один раз на карту**, второе нажатие всё выключит |
| F3 | короткая проба |
| F4 | большая запись этапа 1 |
| N | полёт сквозь стены, включить и выключить |
| B | медленный полёт, включить и выключить |
| I, M | в полёте вверх и вниз |
| L | время в 10 раз быстрее, включить и выключить |
| J | эталонный кадр |
| H | прыжки головой в потолок |
| 1–9, 0, K | отметки этапов 3–5а |
| P, O, U | записи этапа 5а, включаются в нём; до него и после нового `exec hw_on` O и U значат другое |
| Y, U, T, O, X, V, F7, F8 | раздел «Самое важное», таблица там |

F6 и F9 (быстрое сохранение и загрузка) не нажимай. Сохранение на это время отключено.

## 1. Бег и прыжки

1. В консоли набери `hw_1`. Загрузится `d1_trainstation_02`, площадь перед вокзалом. Закрой консоль, нажми **F2**.
2. Найди ровный пол без ступеней, бордюров и предметов. Посмотри вдоль него прямо, на уровень горизонта.
3. Нажми **F3** и убери руки. Игрок сам подпрыгнет, пробежит вперёд, остановится и вернётся, затем откроется консоль.
   - Игрок двигался, в консоли много строк `setpos`: всё работает.
   - Консоль открылась сразу, движения не было: остановись, напиши «F3 не сработала» и переходи к разделу 6.
4. Для F4 места впереди нужно раза в три больше, чем занял пробег F3, и ещё пара метров сзади и справа. Если тесно,
   перейди в другое место и повтори F3.
5. Закрой консоль, нажми **F4** и не трогай мышь и клавиши, пока консоль не откроется с надписью `HW RUN DONE`. Это около
   3,5 минут.
6. Если игрок во что-то упёрся, встань удачнее и нажми F4 ещё раз. Напиши, какая по счёту запись хорошая.

За одно нажатие F4 игра сама делает по три раза:

| Что | Как |
|---|---|
| Обычная скорость и бег без костюма | на первой карте костюма ещё нет, нужны и эти числа |
| Обычная скорость, бег, шаг, движение в приседе | с костюмом: вперёд, стоп, назад, стоп |
| Разгон и путь остановки | видны в тех же пробежках |
| Высота глаз присев относительно стоячей | присесть и встать на месте |
| Высота и длина прыжка | с места, с обычного хода, с бега |
| Управление в воздухе | прыжок с места и «вперёд»; прыжок с хода и «вправо»; прыжок с хода и «назад» |

Два снимка `hw_speed_…` нужны для сверки: на них видна скорость, которую показывает сама игра.

## 2. Шесть эталонных кадров

1. В консоли набери `hw_2`. Загрузится `d1_trainstation_01`, начнётся вступление. Закрой консоль, нажми **L**: время
   пойдёт в 10 раз быстрее.
2. Когда поезд остановится и ты сможешь ходить, снова нажми **L**, затем **F2**. Не раньше: F2 останавливает персонажей,
   и вступление может не закончиться.
3. Включи полёт (**N**) и сними шесть мест из таблицы. Для точной наводки включай медленный полёт (**B**).
4. На каждом месте отпусти клавиши, подожди две секунды, нажми **J** и ещё секунду не двигайся. Интерфейс, оружие и
   прицел исчезнут сами и вернутся. Координаты и углы запишутся вместе с кадром, выписывать ничего не надо.
5. После шестого кадра откроется консоль с `HW all six photos are taken`.

| Кадр | Место | Что должно быть видно |
|---|---|---|
| 1 | платформа у поезда | общий вид: стены, пол, перекрытия |
| 2 | проход с ограждением и турникетом | решётка, сквозь неё видно то, что за ней |
| 3 | главный зал | общий вид зала, много неподвижных предметов |
| 4 | любая комната или стена | резкая граница света и тени |
| 5 | кладовая с ящиками и окном | предметы вблизи и стекло |
| 6 | место, откуда видно улицу | небо, дальние постройки, неровная земля, если она есть |

Места подобраны по описаниям прохождения, а не по самой карте. Если чего-то нет, выбери похожее и напиши, что снял.

- Камера должна быть внутри помещения или улицы, а не в стене и не за краем карты.
- Держи горизонт ровным. Пусть в кадр не попадают крупно люди и экраны: они меняются.
- Если видны чёрные дыры вместо комнат, напиши номер кадра.
- Переснять, например, третий: в консоли `alias hw_shot hw_shot3`, закрыть консоль, снова **J**. Напиши об этом.

## 3. Размеры игрока

Подойдёт та же карта. Нужен короткий коридор: ровный пол, ровный потолок, две стены напротив друг друга, вдоль сторон
карты. Проверка: идёшь вдоль стены, и вверху экрана в строке `pos` заметно меняется только одно из двух первых чисел.

1. **Рост.** Выключи полёт, встань посередине, нажми **H** и убери руки. Игрок подпрыгнет до потолка трижды стоя и трижды
   присев. В конце откроется консоль с `HW HEAD DONE`. Если до потолка он не достал, найди место ниже.
2. **Пол.** Включи полёт, смотри ровно вдоль коридора. Опускайся (**M**), у самого пола включи медленный полёт (**B**).
   Когда пол сожмётся в линию и вот-вот пропадёт, отпусти всё и нажми **1**. Приподнимись и повтори, всего три раза.
3. **Потолок.** То же вверх (**I**), клавиша **2**, три раза.
4. **Стены вплотную.** Выключи полёт. Прижмись к левой стене, отпусти клавиши, нажми **3**. Прижмись к правой, отпусти,
   нажми **4**. Повтори ещё дважды.
5. **Плоскость стен.** Включи медленный полёт, смотри вдоль коридора. Сдвигайся влево, пока левая стена не сожмётся в линию,
   нажми **5**. То же справа, клавиша **6**. Повтори ещё дважды.

## 4. Ступени

Подойди к ступени, бордюру, ящику или уступу. Нужны высоты вокруг предела: что игрок ещё берёт сам и что уже нет.

1. Встань перед предметом на ровном полу, нажми **7**.
2. Секунду иди вперёд, не прыгая.
3. Поднялся сам: остановись наверху и нажми **8**. Упёрся: запрыгни наверх и нажми **9**.

Сделай по три раза на самом высоком предмете, который игрок берёт сам, и на самом низком, который не берёт. Предметы
должны стоять неподвижно. Чем ближе эти две высоты, тем точнее ответ.

## 5. Склоны

1. В консоли набери `hw_3`. Загрузится `d2_coast_03`, берег. Закрой консоль, нажми **F2**. Есть ли там подходящие склоны,
   **не проверено**; запасная карта: `map d2_coast_05`, после неё снова F2.
2. Найди крутой склон, долети до него (**N**), выключи полёт над ним и отпусти клавиши.
3. **Стоишь на месте:** нажми **0**, сделай шаг вверх по склону, снова **0**, так же вниз, влево и вправо. Всего пять
   нажатий на одном ровном участке.
4. **Сползаешь:** не трогая клавиш, нажми **K** и подожди три секунды.
5. Нужны три самых крутых склона, где ты ещё стоишь, и три самых пологих, где уже сползаешь.

## 5а. Вода

Озеро в `d1_canals_01a`: вода без врагов и течения, глубоко. Весь этап **не проверен**.

1. В консоли набери по одной строке:

   ```text
   con_logfile hw_log_4.txt
   map d1_canals_01a
   ```

   Когда карта загрузится, закрой консоль и нажми **F2**. Снова открой консоль и набери:

   ```text
   bind p "echo HW swim; hw_go"
   bind o "echo HW swim up; +jump; hw_s50; -jump"
   bind u "echo HW sink; hw_s100"
   setpos -2950 9080 -40
   setang 0 180 0
   ```

   Ты окажешься в озере, лицом вдоль него. Если стоишь в стене или на суше, долети полётом (**N**) и выключи его.
2. **У поверхности.** Всплыви, смотри ровно вперёд, отпусти клавиши, нажми **P** и ничего не трогай: игрок сам проплывёт и остановится. Вернись, повтори, всего три раза.
3. **Под водой.** Опустись на середину глубины, смотри ровно вперёд, нажми **P**. Три раза. Потом ещё три, держа Shift.
4. **Вверх и вниз.** У дна нажми **O**, три раза. На середине глубины нажми **U** и не трогай ничего две секунды, три раза.
5. **Край.** Найди в озере и у ямы места, где край на разной высоте над водой. Встань в воде вплотную, нажми **7**, попробуй вылезти: «вперёд» и прыжок. Вылез: наверху нажми **8**. Не вылез после пяти попыток: залети наверх полётом, выключи его, нажми **9**.
   Полезные места: `setpos -5030 8960 0` край 20, `setpos -2240 4472 -96` край 49.
6. **Край 56** на `d1_canals_03`: `map d1_canals_03`, F2, открыть воду колесом у (-2208, -47, -1427), подождать полминуты, подплыть к северному краю (-2640, 72). Вылез: **8**, нет: **9**.

Сколько хватает воздуха, снимается отдельно: `weapons.md`, 8.2, № 7. Там F2 нажимать нельзя.

## 6. Закончить

Этот раздел нужен после любого этапа, даже если ты остановился раньше.

1. В консоли набери `exec hw_off`. В настройках видео верни прежнее по снимку с телефона. Затем набери `quit`.
2. В терминале:

   ```sh
   bash ~/headwater-measure/hw.sh finish
   ```

   Напиши `да`, когда игра закрыта. Скрипт заберёт журналы и кадры из папки игры, вернёт `config.cfg` из копии, уберёт
   файлы `hw_*.cfg`, проверит сохранения и соберёт архив.
3. В Steam верни прежние «Параметры запуска» и включи Steam Cloud. Если Steam спросит, какие файлы оставить, выбери
   файлы на этом компьютере.

Скрипт сравнивает сохранения с копией, но сам их никогда не меняет. Если они отличаются, он скажет об этом и покажет, где
копия. Копия остаётся в `~/headwater-measure/done-…/backup`, удалить её можно, когда убедишься, что всё в порядке. Пока
включены читы, достижения не засчитываются; `exec hw_off` их выключает.

### Где что лежит на Linux

| Что | Где |
|---|---|
| Игра | `~/.local/share/Steam/steamapps/common/Half-Life 2` |
| Настройки текущей версии | `hl2_complete/cfg/config.cfg` в папке игры, у старых версий `hl2/cfg/config.cfg` |
| Журналы `hw_log_1.txt`…`hw_log_9.txt` | в `hl2_complete` или `hl2`, **не проверено** |
| Кадры `hw_photo1`…`hw_photo6` (JPEG) и снимки без сжатия (TGA) | там же или в подпапке `screenshots`, **не проверено** |
| Запасной журнал `console.log` | там же, где журналы, **не проверено** |

Искать это руками не нужно: `hw.sh finish` ищет по всей папке игры и переносит найденное в `~/headwater-measure`.

### Как передать на сервер

Нужен один файл: `~/headwater-measure/headwater-results-ДАТА.tar.gz`. Полные журналы остаются у тебя в
`done-…/private`: в них могут быть данные аккаунта. В архив попадают только координаты, метки `HW` и значения настроек.

- Прикрепи архив к сообщению агенту, если чат принимает такие файлы.
- Или скопируй по SSH, подставив имя сервера:

  ```sh
  ssh СЕРВЕР mkdir -p headwater-measure
  scp ~/headwater-measure/headwater-results-*.tar.gz СЕРВЕР:headwater-measure/
  ```

**В репозиторий архив, журналы и кадры не попадают никогда.** На сервере они лежат в `~/headwater-measure`, вне его. В
репозиторий записываются только числа: таблицы в `movement.md` и координаты точек ниже.

Вместе с архивом напиши:

- какие этапы сделаны и какая запись F4 хорошая;
- что на кадрах 1–6, если места другие;
- был ли включён Proton;
- видеонастройки (снимок с телефона подойдёт);
- всё, что пошло не так.

## Если что-то не получилось

| Что видно | Что сделать |
|---|---|
| Консоль не открывается | параметр запуска `-console`; проверь галочку в «Клавиатура» → «Дополнительно» |
| `hw_1` или F3 не отвечают | после запуска игры не набрана команда `exec hw_on` |
| F3 или F4 идут рывками или слишком быстро | не мешает: положение пишется на каждом кадре, а не по часам |
| Игрок застрял зажатым «вперёд» | в консоли `-forward`, `-back`, `-speed`, `-duck` |
| `finish` пишет «точек 0» или не показывает журналов | пришли сообщение скрипта; полный журнал посмотрим вместе |
| Игра упала | сделанное уже в журнале; запусти снова, `exec hw_on` и продолжай с того же этапа |

## Точки эталонных кадров

Заполняет сессия описания по журналу `hw_log_2.txt`. Числа берутся из строки `setpos …;setang …` после метки `HW photo N`. Вторая
такая строка, перед `HW photo end`, должна совпасть с первой: иначе камера двигалась, и кадр не годится.

| Кадр | Что снято | X | Y | Z камеры | Наклон | Поворот | Замечания |
|---|---|---|---|---|---|---|---|
| 1 | | | | | | | |
| 2 | | | | | | | |
| 3 | | | | | | | |
| 4 | | | | | | | |
| 5 | | | | | | | |
| 6 | | | | | | | |

Условия: карта `d1_trainstation_01`, сборка игры ____, 1920×1080, HDR выключен (`mat_hdr_level` ____, ответ
`mat_hdr_enabled` ____), поле зрения 75, сглаживание ____, фильтрация ____, видеоадаптер RTX 3090.

- Вернуться в точку: включить полёт и вставить в консоль ту же строку из журнала [1][9]. Затем набрать `getpos` и сравнить. Если высота
  сместилась, вычесть разницу и повторить.
- 75 градусов это угол по горизонтали для экрана 4:3; на 16:9 кадр шире, 91,3 градуса, а по вертикали всегда 59,8. Установлено по
  картинкам меню, которые нарисовала сама игра (`../formats/bsp-v20.md`, 17.2.1). PCGamingWiki пишет «по вертикали» [3], это не так.

## Команды и источники

Все источники открыты 2026-12-24. Проверки на самой игре не было.

### Подтверждены руководствами для Half-Life 2

| Команды | Источник |
|---|---|
| включение консоли, `sv_cheats`, `map`, `exec`, `bind`, `echo`, `showconsole`, `quit` | [1] |
| `getpos`, `setpos`, `setang`, `cl_showpos`, `noclip`, `sv_noclipspeed` | [1][5] |
| `god`, `notarget`, `sv_infinite_aux_power`, `sv_gravity`, `host_timescale`, `smoothstairs` | [1] |
| `ai_disable`, `sv_autosave`, `save_disable` | [7], последняя и в [1] |
| `give item_suit` | [6] |
| `+forward`, `+back`, `+moveright`, `+speed`, `+walk`, `+duck`, `+jump`, `+moveup`, `+movedown` и их пары с минусом | [1] |
| `cl_drawhud`, `r_drawviewmodel`, `crosshair`, `hud_quickinfo`, `cl_showfps`, `fps_max` | [1] |
| `jpeg` с именем и качеством; `screenshot` | [1][8] |
| `alias`; `wait` внутри `alias` | [8]; [2] |
| `r_portalsopenall` | [2][10] |
| `fov_desired`: 75 обычное и наименьшее значение | [3][4] |
| `mat_hdr_enabled`, `mat_picmip`, `hl2_walkspeed`, `hl2_normspeed`, `hl2_sprintspeed`, `cl_forwardspeed`, `cl_backspeed`, `cl_sidespeed` | [1] |
| `host_framerate` существует и влияет на скорость игры | [1] |
| частота расчётов игры 66,666 в секунду | [3] |
| `-novid`, `-console`, папка `hl2_complete` | [3], папка и в [11] |

### Подтверждены только для других игр Source

| Команды | Где подтверждены | Чем заменить, если не сработают |
|---|---|---|
| `con_logfile` с именем на `.txt` | Half-Life 2: Deathmatch [9] | `console.log` от `-condebug` |
| `-condebug`, файл `console.log` | серверы Source, Left 4 Dead 2 [12] | `condump` [9]: только последние 241 строка |
| `con_drawnotify`, `mat_hdr_level`, `mat_antialias`, `mat_forceaniso` | Half-Life 2: Deathmatch [13] | настройки видео в меню |
| `host_framerate` с числом кадров в секунду, при записи роликов | Team Fortress 2 и общие руководства [14][15] | шаг времени находится по прыжку, см. `movement.md` |
| `alias`, который меняет другой `alias` | Team Fortress 2 [16] | набирать `hw_shot1`…`hw_shot6` через `alias`, как при пересъёмке |
| `sv_friction`, `sv_accelerate`, `sv_airaccelerate` | Half-Life 2: Deathmatch, там скрыты [9] | не нужны, только для справки |

### Не подтверждено

- Что всё это работает в нынешней версии для Linux: руководства её отдельно не описывают.
- Что `wait 1` ждёт ровно один кадр. Источники расходятся: по [16] на ожидание влияют и кадры, и расчёты сервера.
- Что при `host_framerate 66.6667` на один кадр приходится ровно один расчёт движения.
- Что прыжок при `sv_gravity 100` становится выше и достаёт до потолка.
- Что на `d1_trainstation_02` игрок появляется без костюма. Это видно по журналу: скорость с Shift и без него.
- В какую папку пишутся `jpeg` и `screenshot` и какого вида файл даёт `screenshot`.
- Где на Linux лежат облачная копия настроек и файл с номером сборки. Скрипт пропустит их, если не найдёт.
- `save_disable 1` может оставить закрытыми невидимые перегородки на отдельных картах [7]. Поэтому включён `r_portalsopenall`.

### Список

1. K.Grox, «Half-Life 2: Cheat codes and console commands», 2025: https://steamcommunity.com/sharedfiles/filedetails/?id=3087273607
2. «Settings, Tools, and Script's used for speed running», Half-Life 2: https://steamcommunity.com/sharedfiles/filedetails/?id=696457602
3. PCGamingWiki, Half-Life 2: https://www.pcgamingwiki.com/wiki/Half-Life_2
4. «Красивые скриншоты и видео в играх на Source», 2023: https://steamcommunity.com/sharedfiles/filedetails/?id=2869514407
5. University of Utah, Camera Placement: https://my.eng.utah.edu/~cs3660/Resources/cameraplacement.html
6. «Half life 2 Cheats & commands», 2024: https://steamcommunity.com/sharedfiles/filedetails/?id=171789218
7. Руководство по командам одиночной Half-Life 2: https://steamcommunity.com/sharedfiles/filedetails/?id=2598659064
8. TweakGuides, Half-Life 2: https://tweakguides.dmegaming.com/HL2_8.html
9. «List of Common HL2:DM Map Debugging Commands», 2023: https://steamcommunity.com/sharedfiles/filedetails/?id=2889233029
10. Hot Wet Brain, настройки для скоростного прохождения Half-Life 2: https://hotwetbrain.com/hl2
11. «How to RESET the Half-Life 2 configuration», 2024: https://steamcommunity.com/sharedfiles/filedetails/?id=379079748
12. Renode, SRCDS basics: https://renode.space/blog/srcds-source-dedicated-server-basics
13. «Complete HL2DM Console Commands/CVARs LIST», 2014: https://steamcommunity.com/sharedfiles/filedetails/?id=189354886
14. KCode, Source Demo Recording: https://kcode.de/blog/2789-source-engine-demo-recording-and-video-rendering/
15. Team Fortress 2 Wiki, Recording demos: https://wiki.teamfortress.com/wiki/Help:Recording_demos
16. Team Fortress 2 Wiki, Scripting: https://wiki.teamfortress.com/wiki/Scripting

Места для кадров выбраны по прохождениям: https://steamcommunity.com/sharedfiles/filedetails/?id=325764076 и
https://jokingjoystick.com/guide/games/half-life-2/.
