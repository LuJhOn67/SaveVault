# SaveVault changelog

## v1.4 (2026-12-26)

### بالعربي
- **لينكس، Hyprland وأمثاله:** الباكاب لمن تسد اللعبة صار يشتغل بعد إعادة التشغيل (خدمة systemd).
- **لينكس:** أمر `savevault backup --running` يسوي باكاب للعبة الشغالة، تربطه بأي زر من إعدادات الواجهة.
- **الحزم** تقترح الأدوات اللي يحتاجها البرنامج (الإشعارات وكلمة السر ونافذة المجلدات).
- **أيقونة النافذة** على GNOME وغيره تنربط بالبرنامج.

### English
- **Linux, Hyprland and friends:** backing up when a game closes now starts again after a reboot (systemd service).
- **Linux:** `savevault backup --running` backs up the game you're playing; bind it to a key in your desktop.
- **Packages** suggest the tools the program uses (notifications, password keyring, folder picker).
- **Window icon:** the window is now tied to its menu entry on GNOME and others.

## v1.3 (2026-12-10)

### بالعربي
- **المتصفحات:** باكاب وريستور للمفضلة والهستوري وكلمات السر والإضافات والإعدادات مال Chrome و Edge و Brave و Opera و Vivaldi و Firefox، مثل سيفات لعبة.
- **نقل سيفات السويتش:** تكدر تختار البروفايل اللي ينتقل منه وإليه، وسيفات الجهاز (المشتركة بين البروفايلات) تنتقل هم.
- **رخصة مفتوحة:** المشروع صار تحت رخصة GPL-3.0.
- **معلومات البرنامج:** البرنامج صار بيه وصف واسم واضح، حتى Windows Defender يشك بيه أقل.
- **تحديث من داخل البرنامج (ويندوز):** زر "حدّثه" ينزّل الإصدار الجديد ويبدّله ويفتح البرنامج مرة ثانية.
- **محاكيات أكثر:** ePSXe و Project64 و Snes9x و DeSmuME و Flycast و Mupen64Plus.
- **نسخة بالكلاود:** النسخة الثانية تكدر تروح لـ Google Drive أو OneDrive أو Dropbox بدوسة (إذا برنامجهم منصّب)، أو لأي كلاود ثاني عن طريق rclone (يربط Google Drive من المتصفح).
- **باكاب مخصص:** إذا لعبتك مو موجودة بقاعدة البيانات، "ضيف بالاسم" بيه زر "لعبتي مو موجودة: باكاب مخصص" ياخذك لاختيار مجلد سيفاتها.

### English
- **Browsers:** back up and restore bookmarks, history, saved passwords, extensions and settings of Chrome, Edge, Brave, Opera, Vivaldi and Firefox, like a game's saves.
- **Switch save moves:** pick the profile to move from and to, and device saves (shared by all profiles) move too.
- **Open license:** the project is now GPL-3.0-or-later.
- **Program details:** the Windows programs carry a description and publisher, so Windows Defender is less likely to flag them.
- **Update from the window (Windows):** the Update button downloads the new version, swaps it in and opens SaveVault again.
- **More emulators:** ePSXe, Project64, Snes9x, DeSmuME, Flycast and Mupen64Plus.
- **Cloud copy:** the second copy can go to Google Drive, OneDrive or Dropbox in one click (when their app is installed), or to any other cloud through rclone (Google Drive sign-in from the browser).
- **Custom backup:** when a game isn't in the database, Add by name has a "My game isn't here: custom backup" button that takes you to pick its save folder.

## v1.2 (2026-12-06)

### بالعربي
- **ملفات أصغر:** البرنامج صار أصغر بحوالي 27% (النافذة 15 MB بدل 21) وبنفس السرعة.
- **حزم لتوزيعات لينكس الثانية:** `.rpm` لـ Fedora و openSUSE Tumbleweed (`sudo dnf install ./SaveVault-...rpm`)، وحزمة Arch لـ CachyOS و Arch و Manjaro (`sudo pacman -U SaveVault-...pkg.tar.zst`). الـ `.deb` لـ Ubuntu و Debian والـ `.tar.gz` لأي توزيعة ثانية يبقون.
- **البحث عن الألعاب صار أسرع بهواية:** الكتابة بمربع البحث ما تعلك بعد (حرف واحد جان ياخذ ثانيتين تقريباً، هسه أقل من جزء من مية بالثانية). وما تطلع نفس اللعبة مرتين بالنتائج.
- **دعم المحاكيات:** PCSX2 (PS2) و RPCS3 (PS3) و shadPS4 (PS4) و Eden و Yuzu و Suyu و Sudachi و Citron و Ryujinx (سويتش) و DuckStation و Dolphin و PPSSPP و Cemu و Azahar/Lime3DS/Citra و Xenia و Vita3K و RetroArch، بالويندوز واللينكس (وياه Flatpak). ينسوالهم باكاب للسيفات بس، مو للألعاب المنصّبة. المحاكي الپورتابل: دوس "ضيف بالمجلد" واختار مجلد المحاكي نفسه.
- **نقل السيفات بين المحاكيات:** الإعدادات ← المحاكيات ← انقل السيفات... (أو `savevault emu-move`). من Yuzu أو Ryujinx لـ Eden وبالعكس، ومن Citra لـ Azahar، وغيرهم لنفس الجهاز. السيفات القديمة بالمحاكي الثاني تنحفظ أول.
- **ألعاب الأونلاين ما ينسوّالها باكاب:** الألعاب اللي تنلعب أونلاين بس (مثل Fortnite و CS2) تقدمها محفوظ بسيرفرات اللعبة، فـ SaveVault ما يسوّيلها باكاب أبد، لا بإيدك ولا لمن تسد اللعبة ولا بالزر السريع ولا كل كم ساعة.
- **"سوّيلها باكاب على كل حال":** لعبة تنحسب أونلاين بس بيها جزء أوفلاين؟ أشّر عليها بصفحة اللعبة وترجع ينسوالها باكاب.
- **عدّاد الباكابات صار مضبوط:** "باكاب للكل" والأمل الأخير يحسبون بس الألعاب اللي فعلاً انسوالها باكاب.
- **إشعار بالإصدار الجديد:** إذا نزل إصدار أحدث على GitHub يطلعلك شريط فوك تدوس عليه.
- **رجّع كم ملف بس:** بنافذة الريستور دوس "بس كم ملف..." وأشّر على الملفات اللي تريدها. باقي السيفات تبقى مثل ما هي.
- **امسح الباكابات القديمة حسب العمر:** بالإعدادات حدد كم يوم، والباكابات الأقدم تنمسح بعد كل باكاب. آخر باكاب لكل لعبة يبقى دائماً.
- **باكاب الويندوز يرجع باللينكس:** باكاب لعبة ستيم انسوّى بالويندوز، لمن ترجعه باللينكس يروح لمجلد Proton مال اللعبة (مو لمجلدات اللينكس). شغّل اللعبة مرة من ستيم أول حتى ينسوّى المجلد.
- **أداة الـ Steam ID صارت داخل البرنامج:** الإعدادات ← ألعاب السولز ← Steam ID... (أو `savevault souls`). ما تحتاج Python بعد. وصار يبدّل الرقم داخل سيفات Dark Souls III و Sekiro هم (وياهم Elden Ring و Nightreign)، وقبل أي تغيير يفحص التشيك سم مال الملف. Armored Core 6 لا، لأن طريقة ملفه مو معروفة.
- **مثبّتات:** للويندوز `SaveVault-<الإصدار>-setup.exe` (ينصّب لحسابك بس، بدون صلاحيات أدمن، وبيه اختصار بقائمة ابدأ وإلغاء تثبيت)، وللينكس `SaveVault-<الإصدار>-amd64.deb` (`sudo apt install ./SaveVault-...deb`). الـ zip والـ tar.gz يبقون مثل ما هم.
- **باللينكس هم:** الباكاب لمن تسد اللعبة (مساعد صغير بالخلفية وإشعارات)، والباكاب كل كم ساعة (systemd)، وكلمة سر النسخة الثانية (تنحفظ بالـ keyring مال سطح المكتب). الزر السريع بعده للويندوز بس.

### English
- **Smaller files:** about 27% smaller (the window is 15 MB instead of 21), same speed.
- **Packages for more Linux distros:** `.rpm` for Fedora and openSUSE Tumbleweed (`sudo dnf install ./SaveVault-...rpm`), and an Arch package for CachyOS, Arch and Manjaro (`sudo pacman -U SaveVault-...pkg.tar.zst`). The `.deb` for Ubuntu/Debian and the `.tar.gz` for any other distro stay.
- **Much faster game search:** typing in the search box doesn't freeze anymore (one letter took almost 2 seconds, now a few milliseconds), and a game no longer shows up twice in the results.
- **Emulator support:** PCSX2 (PS2), RPCS3 (PS3), shadPS4 (PS4), Eden, Yuzu, Suyu, Sudachi, Citron and Ryujinx (Switch), DuckStation, Dolphin, PPSSPP, Cemu, Azahar/Lime3DS/Citra, Xenia, Vita3K and RetroArch, on Windows and Linux (Flatpak too). Only saves are backed up, not installed games. Portable emulator: press "Add by folder" and pick the emulator's own folder.
- **Move saves between emulators:** Settings → Emulators → Move saves... (or `savevault emu-move`). Yuzu or Ryujinx to Eden and back, Citra to Azahar, and others of the same console. Saves already in the target are kept first.
- **Online-only games are never backed up:** games played only online (Fortnite, CS2...) keep their progress on the game's servers, so SaveVault skips them everywhere: by hand, when the game closes, the quick key, and every few hours.
- **"Back up anyway":** a game counted as online-only that has an offline part? Tick it on the game's page and it gets backups again.
- **Correct backup count:** "Back up all" and Last hope only count games that were really backed up.
- **New version notice:** when a newer release is on GitHub, a bar at the top links to it.
- **Restore only some files:** in the restore window press "Only some files..." and tick the files you want. The other saves stay as they are.
- **Delete old backups by age:** set a number of days in Settings, and older backups are deleted after each backup. The newest backup of each game always stays.
- **Windows backups restore on Linux:** a Steam game's backup made on Windows now goes into the game's Proton folder when restored on Linux (not into Linux folders). Start the game once through Steam first so the folder exists.
- **The Steam ID tool is inside the program now:** Settings → Souls games → Steam ID... (or `savevault souls`). No Python needed anymore. It now also changes the ID inside Dark Souls III and Sekiro saves (plus Elden Ring and Nightreign), and checks the file's own checksums before changing anything. Not Armored Core 6: its file format isn't known.
- **Installers:** Windows `SaveVault-<version>-setup.exe` (installs for your account only, no admin, with a Start menu shortcut and an uninstaller), Linux `SaveVault-<version>-amd64.deb` (`sudo apt install ./SaveVault-...deb`). The zip and tar.gz stay as they are.
- **Now on Linux too:** back up when a game closes (a small background helper with notifications), automatic backups every few hours (systemd timer), and the second-copy password (kept in the desktop keyring). The quick key stays Windows-only.

## 2026-12-04

### بالعربي
- **داتا بيس أكبر: أكثر من 51,000 لعبة (چانت 22,700).** ألعاب ستيم اللي ما إلها مكان سيف بـ PCGamingWiki صارت تنلكه من مجلد سيفات الكلاود مال ستيم. والبحث عن ألعابك صار أسرع (تقريباً 0.2 ثانية بدل 1.5).
- **نسخة لينكس:** نفس النافذة ونفس سطر الأوامر. تلكه ألعاب ستيم اللي تشتغل بـ Proton داخل مجلد Proton مالها، وألعاب اللينكس الأصلية. المساعد والزر السريع والباكاب كل كم ساعة وكلمة السر بعدها للويندوز بس (مخفية باللينكس).
- **زر "الأمل الأخير":** قبل ما تنصّب ويندوز جديد. يسوي باكاب لكل الألعاب، وإذا الباكابات على قرص الويندوز ينقلها للقرص اللي تختاره، وينسخ SaveVault نفسه وياه ألعابك وإعداداتك لهناك. بعد التنصيب تفتحه من هناك وتدوس "ريستور للكل".

### English
- **Bigger game database: 51,000+ games (was 22,700).** Steam games PCGamingWiki has no save folder for are now found through Steam's own cloud-save folder. Finding your games is also faster (about 0.2 s instead of 1.5 s).
- **Linux version:** same window and command line. Finds Steam games played through Proton inside their Proton folder, and native Linux games. The helper, quick key, automatic backups every few hours and the password are Windows-only for now (hidden on Linux).
- **"Last hope" button:** for before you reinstall Windows. Backs up every game, moves the backups off the Windows drive if they're on it, and copies SaveVault itself with your games and settings to the drive you pick. After the reinstall, open it from there and press "Restore all".

## 2026-12-03: second update

### بالعربي
- **شرح خطوة بخطوة:** قسم [Tutorial](README.md#tutorial) بالـ README، من أول تشغيل لحد نقل السيفات لحاسبة جديدة، وبيه شلون تنقل سيف لعبة سولز لحساب ستيم ثاني.
- **نسخة ثانية تلقائية:** الإعدادات ← النسخة الثانية. تختار فلاشة أو مجلد OneDrive أو Google Drive، وكل باكاب جديد ينسخ هناك هم كملف zip عادي. إذا خرب هارد الباكابات تبقى سيفاتك. إذا الفلاشة مو مشبوكة الباكاب يكمل عادي، وزر "انسخ كل الباكابات هسه" يكمّل الناقص.
- **قفل بكلمة سر:** النسخ الثانية تنقفل بتشفير AES-256، و 7-Zip و WinRAR يفتحوها بنفس كلمة السر. كلمة السر تنحفظ مشفّرة بحساب الويندوز مالتك. اكتبها بمكان، لأن بدونها النسخ ما تنفتح.
- **فحص الباكاب:** زر "افحص" يقرا كل ملف بالباكاب ويقارنه بالبصمة اللي انحفظت وياه، حتى تعرف إذا باكاب خربان قبل ما تحتاجه. اكو هم "افحص الكل" للعبة، و"افحص كل الألعاب" بالإعدادات.
- **مقارنة:** زر "قارن..." يطلّع الملفات اللي انضافت أو تغيّرت أو انمسحت، بين الباكاب والسيفات اللي هسه بالحاسبة أو أي باكاب ثاني.
- **زر سريع:** Ctrl+Shift+F5 يسوي باكاب للعبة اللي تلعبها وانت داخلها، ويطلع صوت خفيف وإشعار. تشغّله من الإعدادات.
- **عرض الشبكة:** زر "شبكة" فوق ألعابي يعرض الألعاب بصور ستيم الطولية.
- نافذة الريستور صارت بالعربي هم.

### English
- **Step-by-step guide:** the [Tutorial](README.md#tutorial) section in the README, from the first start to moving saves to a new PC, including how to move a souls game save to another Steam account.
- **Automatic second copy:** Settings → Second copy. Pick a USB drive or a OneDrive / Google Drive folder and every new backup is also copied there as a normal zip, so the saves survive if the backups drive dies. If the drive is unplugged the backup still works, and "Copy all backups now" catches up.
- **Password lock:** second copies can be locked with AES-256; 7-Zip and WinRAR open them with the same password. The password is stored protected by your Windows account. Write it down: without it the copies can't be opened.
- **Check backups:** "Check" reads every file in a backup and compares it with the hash saved at backup time, so a broken backup shows up before you need it. "Check all" does a whole game, Settings → "Check all games" does everything.
- **Compare:** "Compare..." lists the files that are new, changed or deleted between a backup and the saves on the PC now, or any other backup.
- **Quick backup key:** Ctrl+Shift+F5 backs up the game you're playing from inside the game, with a short sound and a notification. Turn it on in Settings.
- **Grid view:** the "Grid" button above My games shows the games as tall Steam library pictures.
- The restore window is translated to Arabic too.

## 2026-12-03

### بالعربي
- **ألعاب الأونلاين تنخفي:** ألعاب مثل Fortnite و CS2 و Valorant و The Finals تقدمها محفوظ بسيرفرات اللعبة، فما تطلع بـ "دوّر على ألعابي" ولا بـ "ألعابي". عليها علامة حمرة "أونلاين بس"، وأكو مربع تأشّر عليه إذا تريد تعرضها. البرنامج يعرفها من صفحة اللعبة بستيم: عندها لعب جماعي وماكو لعب فردي.
- **أداة Steam ID لألعاب السولز** (`tools\souls_steamid.py`): تعرض حسابات ستيم وسيفات ألعاب السولز، وتنقل السيف لمجلد حسابك. ولـ Elden Ring و Nightreign تبدل رقم الحساب داخل ملف السيف وتعيد حساب التشيك سم. وياها دليل `tools\STEAM-ID.md`.

### English
- **Online games are hidden:** games like Fortnite, CS2, Valorant and The Finals keep progress on their servers, so they no longer show in "Find my installed games" or "My games". They get a red "Online only" tag, and a checkbox shows them. A game counts as online-only when its Steam page has multi-player but no single-player.
- **Steam ID tool for souls games** (`tools\souls_steamid.py`): lists Steam accounts and souls saves, and moves a save into your account's folder. For Elden Ring and Nightreign it also changes the Steam ID inside the save and fixes the checksums. Guide: `tools\STEAM-ID.md`.

## 2026-12-02: second update

### بالعربي

**الجديد**
- **باكاب لمن تسد اللعبة:** أيقونة صغيرة جنب الساعة تراقب ألعابك. بعد ما تسد اللعبة بحوالي 15 ثانية تسويلها باكاب (إذا السيفات تغيرت) وتطلعلك إشعار. تشتغل وية الويندوز. كليك يمين عليها: تفتح SaveVault، أو تسوي باكاب هسه، أو توقفها مؤقتاً، أو تسدها.
- **باكاب أصغر وأسرع:** كل باكاب جديد يخزن بس الملفات اللي تغيرت. بالتجربة، ثاني باكاب لسيف حجمه 3 ميغا أخذ 1 كيلوبايت بس.
- **نافذة أحلى:** صور الألعاب من ستيم، بحث وترتيب بقائمة ألعابي، نقطة خضرة على اللعبة الشغالة، ألوان للباكابات (تلقائي، بعد اللعب، قبل الريستور)، أوقات مثل "قبل ساعتين"، وحجم الباكابات على الهارد.
- **واجهة بالعربي:** الإعدادات ← اللغة ← العربي.
- زر **امسح** لباكاب واحد.
- زر **برنامج اللعبة** للألعاب المضافة بالمجلد، حتى يعرف SaveVault شوكت تشتغل.

**تحسينات**
- الريستور يحذرك إذا اللعبة بعدها شغالة.
- التصدير يطلّع دايماً ملف zip عادي ينفتح بأي مكان.
- البرامج اللي تشتغل سوة (النافذة، الباكاب التلقائي، المساعد) ما تكتب على باكابات نفس اللعبة بنفس الوقت.
- الباكابات القديمة (zip) تبقى تشتغل مثل ما هي.

**أوامر جديدة بالـ CLI**
`watch on/off/status` و `running` و `set-exe` و `set-plain`، و `restore --force`.

### English

**New**
- **Back up when a game closes:** a small icon next to the clock watches your games. About 15 seconds after you close one, it backs up the saves (only if they changed) and shows a notification. It starts with Windows. Right-click it to open SaveVault, back up now, pause, or close it.
- **Smaller, faster backups:** new backups only store files that changed. In a test, the second backup of a 3 MB save added just 1 KB.
- **Nicer window:** Steam game pictures, search and sort in My games, a green dot on running games, coloured tags on backups (automatic, after playing, before restore), times like "2 hours ago", and disk space per game.
- **Arabic interface:** Settings → Language → العربي.
- **Delete** button for a single backup.
- **Game program** button for games added by folder, so SaveVault knows when they run.

**Improved**
- Restore warns you if the game is still running.
- Export always makes a normal .zip that opens anywhere.
- The window, the automatic backup and the helper can't write to the same game's backups at the same time.
- Old .zip backups keep working as before.

**New CLI commands**
`watch on/off/status`, `running`, `set-exe`, `set-plain`, and `restore --force`.
