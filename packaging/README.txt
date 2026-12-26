HEADWATER, an early test version
================================

Headwater plays Half-Life 2 from your own copy. It is an open engine written from
scratch, not a product of Valve. The files of the game are not inside: install
Half-Life 2 through Steam first.

You need a graphics card with a Vulkan driver (almost any of the last ten years).

Windows  Unpack the zip and start headwater.exe. Windows may warn about an unknown
         publisher, because the program is not signed: "More info", "Run anyway".
Linux    Unpack the archive and run ./install.sh, or install the .deb:
         sudo apt install ./headwater_*.deb
         Then start Headwater from the menu of applications. It needs glibc 2.39 or newer:
         Debian 13, Ubuntu 24.04, Mint 22, Fedora 40 or newer, or an up-to-date Arch.

It finds the game by itself. If it does not, drop the folder "Half-Life 2" on the window.

Something went wrong? Press F8 right then, or choose "Report a problem" in the menu, and write
a few words. That makes one zip file in the folder "Headwater" of your documents and shows it.
Send it to whoever gave you Headwater. If the program stops by itself, it offers the same.
If not even the menu opens, send the log:
  Windows  %LOCALAPPDATA%\Headwater\headwater.log
  Linux    ~/.local/state/headwater/headwater.log
Nothing is ever sent by itself.


HEADWATER, ранняя пробная версия
================================

Headwater запускает Half-Life 2 из вашей купленной копии. Это открытый движок, написанный
с нуля, а не продукт Valve. Файлов игры внутри нет: сначала поставьте Half-Life 2 через Steam.

Нужна видеокарта с драйвером Vulkan, подойдёт почти любая за последние десять лет.

Windows  Распакуйте zip и запустите headwater.exe. Windows может предупредить о неизвестном
         издателе, потому что программа не подписана: «Подробнее», «Выполнить в любом случае».
Linux    Распакуйте архив и запустите ./install.sh или поставьте .deb:
         sudo apt install ./headwater_*.deb
         Потом запустите Headwater из меню приложений. Нужна glibc 2.39 или новее: Debian 13,
         Ubuntu 24.04, Mint 22, Fedora 40 и новее или обновлённый Arch.

Игру программа находит сама. Если не нашла, перетащите в окно папку «Half-Life 2».

Что-то пошло не так? Нажмите в этот миг F8 или выберите в меню «Сообщить об ошибке» и напишите
пару слов. Получится один файл zip в папке «Headwater» ваших документов, программа её откроет.
Перешлите его тому, кто дал вам Headwater. Если программа остановилась сама, она предложит то же.
Если не открывается даже меню, пришлите журнал:
  Windows  %LOCALAPPDATA%\Headwater\headwater.log
  Linux    ~/.local/state/headwater/headwater.log
Сама программа ничего не отправляет.
