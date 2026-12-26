# Описания

Движок пишется по этим текстам, а не по чужому коду. Описание составляет одна сессия по файлам купленной игры и открытым
источникам, код по нему пишет другая. Почему так: [AGENTS.md](../AGENTS.md).

Пометки в текстах: **[файлы]** видно в файлах игры, **[вывод]** следует из них, **[решение]** выбрали сами, и рядом стоит довод,
**[неизвестно, N]** как в самой игре, мы не знаем.

Лицензия описаний: [CC BY-SA 4.0](LICENSE.md). Собрать движок: [build.md](build.md). Что готово и что дальше: [roadmap.md](roadmap.md).

## Файлы игры

| Файл | О чём |
|---|---|
| [game-content.md](formats/game-content.md) | какие папки и архивы VPK есть у игры и где что искать |
| [bsp-v20.md](formats/bsp-v20.md) | карта |
| [materials.md](formats/materials.md), [textures.md](formats/textures.md) | материалы и текстуры |
| [models.md](formats/models.md), [animation.md](formats/animation.md) | модели и их движения |
| [particles.md](formats/particles.md) | огонь, дым, кровь, искры, пар |
| [sound.md](formats/sound.md) | записи, сценарии звуков, фоны |

## Как ведёт себя игра

| Файл | О чём |
|---|---|
| [map-logic.md](behaviour/map-logic.md) | сигналы, триггеры, двери, поезда |
| [map-physics.md](behaviour/map-physics.md) | предметы: вес, соединения, обломки, тела |
| [map-transition.md](behaviour/map-transition.md) | что переходит на следующую карту |
| [movement.md](behaviour/movement.md) | движение игрока |
| [weapons.md](behaviour/weapons.md) | оружие, вещи, урон, здоровье, костюм |
| [enemies.md](behaviour/enemies.md) | враги, Аликс, Барни, пёс, отряд |
| [helicopter.md](behaviour/helicopter.md) | вертолёт, ганшип, десантный корабль, БТР, турели, пулемёты |
| [vehicles.md](behaviour/vehicles.md) | катер, багги, кран |
| [acting.md](behaviour/acting.md), [talk.md](behaviour/talk.md) | сцены; как люди отвечают игроку |
| [opening.md](behaviour/opening.md), [screens.md](behaviour/screens.md) | вступление; живые экраны |
| [hud.md](behaviour/hud.md), [flashlight-zoom.md](behaviour/flashlight-zoom.md) | числа и значки на экране; фонарик и приближение |
| [menu-saves.md](behaviour/menu-saves.md) | меню, главы, настройки, записи |
| [sound.md](behaviour/sound.md) | что, когда и как громко звучит |

## Дорога по картам

Что стоит на пути игрока, шаг за шагом: [лаборатория Илая](behaviour/way-eli-town.md),
[Рейвенхольм](behaviour/way-ravenholm.md), [побережье](behaviour/way-coast.md), [тюрьма](behaviour/way-prison.md),
[город](behaviour/way-city.md), [Цитадель](behaviour/way-citadel.md).

Чего файлы не говорят и что надо измерить в самой игре: [measuring.md](behaviour/measuring.md).
