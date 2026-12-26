<img src="assets/icon.svg" width="64" height="64" alt="">

# Headwater

An open engine, written from scratch in Rust and Vulkan, that plays Half-Life 2 from your own copy. No files of the game are included.

**Early test version.** The way from the station to the end of Ravenholm is open. The coast, the prison and the city can be played map by map.
The Citadel is not there yet.

## Install

You need Half-Life 2 from Steam and a graphics card with a Vulkan driver. Get a package from
[Releases](https://github.com/tzarame/headwater/releases):

| System | Package |
|---|---|
| Windows | `headwater-windows.zip`: unpack, start `headwater.exe` |
| Debian 13, Ubuntu 24.04 or newer | the `.deb` |
| Arch, Fedora and others | `headwater-linux.tar.gz`: unpack, run `headwater/install.sh` |

Headwater finds the game by itself. If not, drop the folder "Half-Life 2" on its window.

Something wrong? Press F8 in the game: it saves a report and sends nothing by itself.

**Please do not send code** from Valve's leaks, the Source SDK or other Source engines, and do not paste it into issues.

## More

- [Guide in Russian](README.ru.md): what works, keys, gamepad, troubleshooting
- [Build it yourself](docs/build.md), [plan](docs/roadmap.md), [rules for contributors](AGENTS.md) (in Russian)

Code: [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE). Descriptions in `docs`: [CC BY-SA 4.0](docs/LICENSE.md).

Not affiliated with Valve. Half-Life, Source and Steam belong to Valve.
