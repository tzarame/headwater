# Сборка и проверка

Проверено на Debian 13, x86_64. Права администратора нужны, только чтобы поставить недостающие пакеты.

## Собрать и запустить

Для сборки нужны Rust (пункт 1 ниже), компиляторы C и C++, CMake и заголовочные файлы X11, Wayland, PulseAudio и ALSA: из них
собирается SDL3, окно, ввод и звук. Без файлов PulseAudio и ALSA сборка тоже пройдёт, но движок будет молчать. Ни Zig, ни `glslc`, ни проверочный слой Vulkan для этого не нужны. В Debian и Ubuntu:

```sh
sudo apt install git curl gcc g++ make cmake pkg-config \
  libx11-dev libxext-dev libxcursor-dev libxi-dev libxfixes-dev libxrandr-dev \
  libwayland-dev libxkbcommon-dev libegl-dev libdecor-0-dev libdrm-dev libgbm-dev \
  libpulse-dev libasound2-dev
```

В Arch и CachyOS (если `pacman` предложит заменить `rust` на `rustup`, соглашайтесь):

```sh
sudo pacman -S --needed git rustup base-devel cmake libx11 libxext libxcursor libxi libxfixes libxrandr wayland libxkbcommon \
  libglvnd libdecor libdrm mesa vulkan-icd-loader vulkan-tools libpulse alsa-lib
```

В других системах пакеты называются иначе: https://wiki.libsdl.org/SDL3/README-linux.

Для запуска нужны драйвер видеокарты с Vulkan и загрузчик `libvulkan.so.1` (пакет `libvulkan1`). В GNOME на Wayland рамку окна рисует
`libdecor-0-plugin-1-gtk`; без него окно без рамки, но работает.

```sh
cargo build --release
./target/release/headwater open "/games/Half-Life 2" hl2 d1_trainstation_01
./target/release/headwater shot "/games/Half-Life 2" hl2 d1_trainstation_01 frame.png --at 0,0,64 --look 0,90
```

Первая сборка собирает SDL3 и идёт около минуты дольше. Вся справка: `headwater --help`.

Посмотреть на проверочную карту без купленной игры:

```sh
cargo run -p headwater-test-game --example write -- /tmp/lantern
./target/release/headwater open /tmp/lantern lantern cellar
```

Число после папки добавляет карту `crowd`, где столько же столбов в ряду и рядов: по ней видно, как движок справляется с большими картами.
Для `100` это 10 000 brush.

## Подготовка машины к проверке

1. Rust. Поставить `rustup` с https://rustup.rs. Нужная версия Rust, `rustfmt`, `clippy` и цели для ARM64 и Windows
   записаны в `rust-toolchain.toml`. В корне репозитория выполнить:

   ```sh
   rustup toolchain install
   ```

2. Zig 0.17.1. Он нужен как компоновщик для ARM64 и Windows. Контрольная сумма взята из
   https://ziglang.org/download/index.json.

   ```sh
   cd "$(mktemp -d)"
   curl -fO https://ziglang.org/download/0.17.1/zig-x86_64-linux-0.17.1.tar.xz
   echo "3581863e3cbcfd0fce0efc682ce7e9e93da96668a977791d356a26d2a7e9b17a  zig-x86_64-linux-0.17.1.tar.xz" | sha256sum -c &&
     mkdir -p ~/.local/share/zig ~/.local/bin &&
     tar -xJf zig-x86_64-linux-0.17.1.tar.xz -C ~/.local/share/zig &&
     ln -s ~/.local/share/zig/zig-x86_64-linux-0.17.1/zig ~/.local/bin/zig
   ```

   Папка `~/.local/bin` должна быть в `PATH`: `zig version` выводит `0.17.1`.

3. cargo-zigbuild, связывает cargo с Zig. Cargo сам сверяет контрольную сумму с crates.io.

   ```sh
   cargo install --locked cargo-zigbuild --version 0.24.1
   ```

4. Пакеты для тестов, если их нет: `xvfb` (экран в памяти), `glslc` (компилятор шейдеров) и `mesa-vulkan-drivers`: в нём программный
   Vulkan (llvmpipe). `cargo xtask check` рисует только им, даже если есть видеокарта. Отдельные тесты запускай так же:
   `VK_LOADER_DRIVERS_SELECT='*lvp*' cargo test`.

5. Проверочный слой Vulkan. Тесты включают его всегда и без него не проходят. С правами администратора: пакет
   `vulkan-validationlayers`. Без них (Debian):

   ```sh
   cd "$(mktemp -d)"
   apt-get download vulkan-validationlayers
   dpkg-deb -x vulkan-validationlayers_*.deb .
   target=~/.local/share/vulkan
   mkdir -p "$target/explicit_layer.d"
   cp usr/lib/x86_64-linux-gnu/libVkLayer_khronos_validation.so "$target/"
   sed "s#\"libVkLayer_khronos_validation.so\"#\"$target/libVkLayer_khronos_validation.so\"#" \
     usr/share/vulkan/explicit_layer.d/VkLayer_khronos_validation.json \
     > "$target/explicit_layer.d/VkLayer_khronos_validation.json"
   ```

   Загрузчик Vulkan сам смотрит в эту папку, `VK_LAYER_PATH` не нужна. Проверка: `vulkaninfo --summary` показывает
   `VK_LAYER_KHRONOS_validation`. Включить слой при ручном запуске: параметр `--validate`. Ошибки идут в вывод, код завершения при них
   не равен нулю.

## Проверка

```sh
cargo xtask check
```

Команда проверяет, что нет файлов игры, что собранные шейдеры совпадают с исходными, затем оформление кода. После этого одновременно идут две очереди, каждой
достаётся половина ядер:

- замечания clippy, тесты, сборка под Linux x86_64;
- сборки под Linux ARM64 и Windows x86_64.

После ошибки остальные шаги всё равно выполняются, чтобы увидеть все ошибки сразу. Код завершения при любой ошибке не
равен нулю. Собранное лежит в `target/`.

На 4 ядрах первый запуск идёт около 3 минут, повторный около 25 секунд. Самый первый на машине дольше ещё на несколько минут: Zig собирает
библиотеки для Windows и хранит их в `~/.cache/zig`.

Полный экран и сворачивание с настоящим оконным менеджером проверяет отдельный тест, ему нужен `openbox`:

```sh
cargo test -p headwater --test window -- --ignored
```

Картинки меню с настоящей игрой, чтобы посмотреть на них глазами. Нужны `xvfb` и купленная игра, экран и видеокарта не нужны. В
репозиторий тест их не пишет:

```sh
HEADWATER_GAME="/games/Half-Life 2" HEADWATER_PICTURES=~/pictures HEADWATER_VIEWS=hl2:640x480,ep2:1920x1080 \
  VK_LOADER_DRIVERS_SELECT='*lvp*' cargo test -p headwater --test window -- --ignored pictures_of
```

## Пакеты

```sh
packaging/build.sh ~/headwater-release
```

Собирает из закоммиченного состояния три пакета: `headwater-linux.tar.gz`, `headwater_…_amd64.deb` и `headwater-windows.zip`. В каждом лежат
программа, памятка `packaging/README.txt`, наши лицензии и `THIRD-PARTY.txt` и `RUST-LIBRARY.html` с лицензиями всех библиотек внутри: без них программу
раздавать нельзя. Файлов игры в пакетах нет.

Для пакетов под Linux нужна `glibc` 2.39 или новее, то есть Debian 13, Ubuntu 24.04 и новее. Программа для Windows не
подписана, поэтому Windows предупреждает о неизвестном издателе.

## Записи: новое поле, новый класс

Полная запись хранит состояние логики. Под каждым типом стоит список его полей, `keep!`; новое поле или новый вид объекта не
компилируется, пока о нём не решили:

| Куда вписать | Когда |
|---|---|
| в первый список | после загрузки значение нужно таким же |
| `new { поле: значение }` | его можно найти заново; значение может брать другие поля: `before: place`. «Всегда одно и то же» пиши только после проверки: у летающих врагов оказались свои `numbers` |
| `later { Вид }`, только у `Kind` и `Game` | сохранять ещё не умеем: карта, где это есть, полной записи не получает |

Новому типу внутри состояния нужен свой `keep!` сразу под ним. `HashMap` в состоянии не бывает: порядок в нём случайный. Номер
строения записи считается из этих списков сам. Подробности: начало `crates/world/src/keep.rs`; состояние всей игры:
`crates/game/src/save.rs`.

Проверяется это само: в тестах `crates/game` каждый 16-й шаг игра записывается, загружается и идёт дальше. Поэтому тест, который
проверяет новый класс, проверяет и его запись. Упал и непонятно почему:

```sh
HEADWATER_RELOADS=never cargo test -p headwater-game    # без записей: дело в них?
HEADWATER_RELOADS=1 cargo test -p headwater-game        # перед каждым шагом
HEADWATER_RELOADS=strict cargo test -p headwater-game   # то же, и падает на том, чего сохранять ещё не умеем
```

На картах игры то же сравнивает пример: шаги до записи, загрузка, ещё шаги, рядом та же игра без записи. Одинаковы должны быть все
события, сигналы и числа. Отдельно считаются только свободные вещи и игрок среди них: библиотека физики не отдаёт силы касаний и
запас вокруг тел, поэтому падающая куча после загрузки может лечь иначе. Вещи, что лежат, остаются на месте:

```sh
cargo run --release -p headwater-game --example saves -- "/games/Half-Life 2" hl2 5,30,120 30 d1_trainstation_02 d1_canals_01
```

## Сравнение света с игрой

Внутри карт HL2 лежат маленькие картинки, которые нарисовала сама игра (`docs/formats/bsp-v20.md`, 17.2). После правок света и материалов
можно сравнить с ними движок. Нужна установленная игра, в файлы ничего не пишется:

```sh
cargo run --release -p headwater-render --example frames -- "/games/Half-Life 2" hl2 \
  d1_trainstation_01 -4992,-1248,41 -7360,-1600,448 d1_town_01
```

После имени карты идут места; карта без мест означает все её места. Для каждого места выводятся три числа: во сколько раз движок ярче игры
в сумме, то же для среднего (медианного) пикселя и средняя разница на экране в шагах от 0 до 255. Хорошо, когда первые два близки к 1,
а третье мало. Двери, предметы, люди, вода и отражения не рисуются, а все лампы включены: так сделаны и картинки игры.

Картинки меню игра тоже нарисовала сама, и на них есть всё: туман, вода, люди, верёвки, огни (`docs/formats/bsp-v20.md`, 17.2.1). Сравнить с ними:

```sh
cargo run --release -p headwater-render --example frames -- "/games/Half-Life 2" hl2 menu
```

После `menu` можно назвать карты, например `background02`. Для каждой картинки выводятся три числа: средняя ошибка цвета от 0 до 1 при лучшей общей
яркости, она же без подгонки яркости и сама эта яркость.

## Шейдеры

Исходные тексты и собранные файлы `.spv` лежат рядом в `crates/render/shaders/`, поэтому для сборки движка `glslc` не нужен. После правки:

```sh
cargo xtask shaders
```

Другая версия `glslc` может дать другие байты, тогда `cargo xtask check` попросит собрать шейдеры заново. Сейчас они собраны
shaderc 2025.2.

## SDL3

Собирается из исходных текстов пакета `sdl3-src` и входит в программу целиком. Настройки: `crates/platform/sdl.cmake`, лишние части
выключены в `crates/platform/Cargo.toml`. X11 и Wayland SDL загружает при запуске, поэтому программа работает и там, где есть
только одно из них. Сборка под ARM64 пока без X11 и Wayland: у консоли их нет, а для обычного ПК на ARM64 нужно будет убрать
`sdl-unix-console-build` и собирать на самой машине. Звук под ARM64 идёт только через PulseAudio или
PipeWire, который его заменяет: заголовочных файлов ALSA для ARM64 на машине сборки нет.

## Звук

Послушать карту без окна и звуковой карты можно через запись: пример проходит заданный путь и пишет WAV.

```sh
cargo run --release -p headwater-sound --example record -- "/games/Half-Life 2" hl2 d1_trainstation_02 ~/walk.wav \
  at=-3260,-2025,66 wait=1 look=0,0 use wait=1 to=-3140,-2025 to=-3000,-2048 wait=5
```

Кто дошёл до выхода карты, идёт дальше по следующей: вместо загрузки в записи секунда тишины.

В записи звуки игры, поэтому в папку с репозиторием пример писать отказывается. Все действия описаны в начале
`crates/sound/examples/record.rs`. Пример `survey` читает все звуки игры или прогоняет карты.

Что попало бы на звуковую карту из самого движка: `SDL_AUDIO_DRIVER=disk SDL_AUDIO_DISK_OUTPUT_FILE=~/output.raw`, это числа f32, два канала,
44 100 Гц.

## Оружие и экран

Сыграть кусок карты без окна и сохранить картинки с оружием в руках, числами и следами на стенах:

```sh
cargo run --release -p headwater-hud --example play -- "/games/Half-Life 2" hl2 d1_canals_01 ~/pictures \
  at=686,-3376,390 give=suit give=weapon_pistol ammo=20 health=40 wait=1 aim=736,-3376,436 use=1.5 shot=charger
```

Все действия описаны в начале `crates/hud/examples/play.rs`. На картинках игра, поэтому в папку с репозиторием пример писать отказывается.

Временные числа, которых нет в файлах игры (дальность ломика, разброс, урон от падения и другие), лежат все вместе в
`crates/world/src/decisions.rs`, у каждого номер замера из `docs/behaviour/weapons.md`, 8.2. Такие же числа врагов лежат в
`crates/game/src/enemies/numbers.rs`, номера замеров там из `docs/behaviour/enemies.md`, 10.

Прогнать карты с врагами без окна, игрок неуязвим. С `visit` на карте сразу есть всё, что лежит в шаблонах, и игрок по очереди
попадает к каждому врагу:

```sh
cargo run --release -p headwater-game --example run_maps -- "/games/Half-Life 2" hl2 60 d1_canals_03 d1_canals_05 visit
```

Бой полицейских карты с игроком, который стоит, стреляет в ответ или через пять секунд прячется: когда первый выстрел,
сколько выстрелов и попаданий, сколько потеряно здоровья:

```sh
cargo run --release -p headwater-game --example fight -- "/games/Half-Life 2" hl2 d1_canals_01 60 "barrelpush_cop*" 200,-3430,265 shoot
```

Поставить на карту врагов, убить их и посмотреть, как они падают: когда тело затихло, насколько суставы вышли за пределы, не
ушла ли часть сквозь пол, сколько стоит шаг. Картинки по желанию (`picture=`, описано в начале примера):

```sh
cargo run --release -p headwater-game --example fall -- "/games/Half-Life 2" hl2 d1_canals_01 npc_metropolice 736,-3400,381 6 0.5
```

Сесть в катер карты, проехать прямо или по точкам и вылезти: как глубоко он сидит, как быстро едет, где остановился. С
`random=600,1` вместо этого десять минут нажимаются случайные клавиши. `before=2.5` садится через 2,5 с, а не через 10:

```sh
cargo run --release -p headwater-game --example drive -- "/games/Half-Life 2" hl2 d1_canals_06 11000,9100
```

Временные числа катера лежат в `crates/game/src/decisions.rs` вместе с остальными, номера замеров там из `docs/behaviour/vehicles.md`, 12.

Числа и значки рисует шрифт из файлов игры. Подписи и субтитры рисует PT Sans Caption Bold (ParaType, SIL Open Font License 1.1) из `assets/fonts/`,
лицензия лежит рядом. Он входит в программу целиком. Язык подписей берётся из `LANG`.

## Файлы игры

Проверяются все файлы, которые git уже отслеживает или добавил бы: по имени, расширению и первым байтам. Списки лежат в
`xtask/src/game_files.rs`. Проверка не видит:

- файлы из `.gitignore`, если они не добавлены в git;
- прошлые коммиты: файл, который добавили и потом удалили, остаётся в истории;
- файлы игры внутри zip и других архивов;
- звук, картинки и тексты обычных форматов (`.wav`, `.mp3`, `.txt`, `.cfg`): по ним нельзя понять, что они из игры.

Поэтому «проверка прошла» не доказывает, что файлов игры нет. За этим следит и автор изменения.
