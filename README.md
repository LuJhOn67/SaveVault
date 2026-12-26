# SaveVault

أداة تاخذ سيفات الألعاب وتسوي إلها باكاب (ملف zip)، تنقله لأي مكان (فلاشة، هارد ثاني، مجلد سحابي)، وترجعه لمكانه أو لحاسبة ثانية.
Back up game saves to zip files, move them anywhere, and restore them to where the game reads them, on this PC or another.

## Tutorial

### بالعربي

**1. أول تشغيل**
- فك ملف `SaveVault-v1.zip` بأي مجلد ودوس دبل كليك على `SaveVault.exe`.
- يسألك "وين تريد تنحفظ الباكابات؟". اختار مجلد على هارد غير هارد الويندوز (مثلاً `D:\SaveVault Backups`)، حتى إذا خرب C: أو انمسح تبقى الباكابات.
- أول مرة البرنامج ينزّل قاعدة بيانات الألعاب (حوالي 18 ميغا) بالخلفية.

**2. ضيف ألعابك**
- دوس **"دوّر على ألعابي المنصّبة"**، يطلعلك كل لعبة سيفاتها موجودة بالحاسبة.
- أشّر على الألعاب اللي تريدها (أو **"أشّر الكل"**) ودوس **"ضيف المأشّرة"**.
- لعبة مو منصّبة؟ **"ضيف بالاسم"**. لعبة مو موجودة بالقاعدة؟ **"ضيف بالمجلد"**، أو من "ضيف بالاسم" دوس **"لعبتي مو موجودة: باكاب مخصص"**، واختار مجلد السيفات مالها.

**3. سوّي باكاب**
- اختار اللعبة من **ألعابي**، واكتب ملاحظة إذا تريد (مثلاً "قبل الزعيم")، ودوس **"باكاب هسه"**.
- **"باكاب للكل"** فوق يسوي باكاب لكل الألعاب سوة.

**4. خلّي الباكاب يصير وحده**
- أشّر على **"باكاب لمن أسد اللعبة"**: أيقونة جنب الساعة تسوي باكاب بعد ما تسد اللعبة بحوالي 15 ثانية.
- أشّر على **"وكمان كل ... ساعات"**: باكاب تلقائي حتى لو البرنامج مسدود.
- **الزر السريع:** الإعدادات ← أشّر على **"Ctrl+Shift+F5 يسوي باكاب للعبة اللي ألعبها"**. بعدها دوس Ctrl+Shift+F5 وانت داخل اللعبة، وتسمع صوت خفيف لمن ينحفظ. يفيد بالألعاب اللي ما بيها حفظ تلقائي.

**5. رجّع سيف (ريستور)**
- اختار اللعبة، اختار الباكاب من القائمة، ودوس **"ريستور"** (أو دبل كليك على الباكاب).
- سد اللعبة أول. البرنامج يسوي باكاب للسيفات اللي هسه قبل ما يبدلها، فما يضيع شي.
- تريد تشوف شنو راح يتغير قبل؟ دوس **"قارن..."**: يطلّع الملفات الجديدة واللي تغيّرت واللي انمسحت.

**6. نسخة ثانية بمكان ثاني**
- الإعدادات ← **النسخة الثانية** ← **"ضبّطها..."** ← **"اختار مجلد..."**. اختار فلاشة أو مجلد OneDrive أو Google Drive.
- من هسه كل باكاب جديد ينسخ هناك هم كملف zip عادي.
- **الكلاود:** إذا عندك برنامج Google Drive أو OneDrive أو Dropbox (أو iCloud، Box، Nextcloud، pCloud)، يطلع زر باسمه تحت **"الكلاود"**. دوسه والنسخ تنحط بمجلده، والبرنامج يرفعها.
- **بدون برنامج الكلاود** (أو MEGA، S3، و70 غيرها): يحتاج برنامج rclone المجاني. دوس **"نصّب rclone"**، وبعدين **"اربط Google Drive"** (يفتح المتصفح تسجّل دخول) أو **"كلاود ثاني..."**. النسخ تنعمل أول بمجلد `cloud copies` جنب الإعدادات، وبعدين rclone يرفعها لمجلد SaveVault بالكلاود. ومن سطر الأوامر: `savevault mirror gdrive:SaveVault`.
- تريد تقفلها؟ اكتب كلمة سر ودوس **"احفظ كلمة السر"**. **اكتب كلمة السر بمكان**، لأن بدونها النسخ ما تنفتح.
- إذا الفلاشة جانت مو مشبوكة، رجّعها ودوس **"انسخ كل الباكابات هسه"**.

**7. تأكد إن الباكابات سليمة**
- **"افحص"** لباكاب واحد، **"افحص الكل"** لكل باكابات اللعبة، أو الإعدادات ← **"افحص كل الألعاب"**.

**8. حاسبة جديدة أو ويندوز جديد**
- **قبل** ما تنصّب الويندوز دوس **"الأمل الأخير"** واختار مجلد على قرص غير C:. يسوي باكاب لكل الألعاب، وإذا الباكابات على C: ينقلها لهناك، وينسخ SaveVault نفسه وياه إعداداتك. بعد التنصيب افتح `SaveVault.exe` من ذاك المجلد ودوس **"ريستور للكل"**.
- نصّب SaveVault، واختار نفس مجلد الباكابات (أو فلاشة النسخة الثانية واستورد منها بـ **"استورد zip"**).
- دوس **"ريستور للكل"**: كل لعبة يرجعلها أحدث باكاب بمكانها.

**9. أشياء ثانية**
- **"شبكة"** فوق ألعابي: يعرض الألعاب بصور ستيم الطولية.
- **"صدّر الأحدث..."**: ينسخ باكاب كملف zip ينفتح بأي مكان، مثلاً حتى تنطيه لصديق.
- الإعدادات ← **اللغة**: العربي أو English.

**10. نقل سيف لعبة سولز لحساب ستيم ثاني**

سيفات ألعاب السولز مربوطة برقم حساب ستيم (Steam ID): السيف يكون بمجلد اسمه رقم الحساب، و Elden Ring و Nightreign و Dark Souls III و Sekiro يكتبون الرقم داخل ملف السيف هم. فإذا نقلت السيف لصديقك أو لحسابك الثاني بدون ما تبدل الرقم، اللعبة ترفضه. SaveVault يبدله وحده: الإعدادات ← **ألعاب السولز** ← **Steam ID...**.

*اللي يعطي السيف:*
1. سد اللعبة، وبـ SaveVault اختار اللعبة ودوس **"باكاب هسه"** وبعدين **"صدّر الأحدث..."**.
2. دز ملف الـ zip للشخص الثاني.

*اللي ياخذ السيف:*
1. طفي Steam Cloud للعبة: بستيم كليك يمين على اللعبة ← Properties ← General ← طفي Steam Cloud. لا يرجّعلك السيف القديم.
2. شغّل اللعبة مرة وحدة وسدها، حتى يتسوّى مجلد حسابك.
3. بـ SaveVault دوس **"استورد zip"** واختار الملف، وبعدين اختار الباكاب ودوس **"ريستور"**. السيف ينحط بمجلد رقم حساب صاحبه، فسيفك ما ينلمس بهالخطوة.
4. الإعدادات ← **ألعاب السولز** ← **Steam ID...**. تطلعلك حسابات ستيم اللي بالحاسبة، والمجلدات اللي بيها سيفات، وكل مجلد لأي حساب.
5. اختار اللعبة، خلي "وبدّل الرقم داخل السيف هم" مأشّر، ودوس **"انقله للحساب اللي داخل هسه"**. ينسخ بس وما يمسح شي، وسيفك اللي جان بمجلدك يتحفظ أول بمجلد `..._before-move_<الوقت>`. وقبل ما يغيّر الملف يفحص التشيك سم مالته، وإذا ما طابقت يوكف وما يغيّر شي.
6. شغّل اللعبة.

إذا عندك ملف السيف بس (`ER0000.sl2`، `NR0000.sl2`، `DS30000.sl2`، `S0000.sl2`)، دوس **"بدّل الرقم بملف..."** واختاره، وبعدين حطه بمجلد حسابك (مثلاً `%APPDATA%\EldenRing\<رقمك>`). تنحفظ نسخة من الأصلي جنبه.

من سطر الأوامر: `savevault souls` (القائمة)، `savevault souls move EldenRing --swap` (إذا أكو أكثر من مجلد قديم: `--from <الرقم القديم>`)، `savevault souls swap "D:\Saves\ER0000.sl2"`.

تبديل الرقم داخل الملف يشتغل لـ Elden Ring و Nightreign و Dark Souls III و Sekiro. Dark Souls II و Remastered و Armored Core 6 ينقلهن للمجلد بس (طريقة ملف AC6 مو معروفة، فما نلعب بيها).

### English

**1. First start**
- Unzip `SaveVault-v1.zip` anywhere and double-click `SaveVault.exe`.
- It asks where backups should go. Pick a folder on a different drive from Windows (e.g. `D:\SaveVault Backups`), so a broken or wiped C: doesn't take your backups with it.
- The game database (about 18 MB) downloads in the background the first time.

**2. Add your games**
- Press **Find my installed games** to see every game with saves on this PC.
- Tick the ones you want (or **Select all**) and press **Add selected**.
- Not installed? **Add by name**. Not in the database? **Add by folder**, or **My game isn't here: custom backup** in Add by name, and pick its save folder.

**3. Back up**
- Pick the game in **My games**, type a note if you like (e.g. "before the boss") and press **Back up now**.
- **Back up all** at the top does every game.

**4. Let it back up on its own**
- Tick **Back up when I close a game**: the icon next to the clock backs up each game about 15 seconds after it closes.
- Tick **Also every ... hours**: automatic backups even when SaveVault is closed.
- **Quick key:** Settings → tick **Ctrl+Shift+F5 backs up the game I'm playing**. Press Ctrl+Shift+F5 in the game and you hear a short sound when it's saved. Handy for games without autosave.

**5. Restore**
- Pick the game, pick a backup and press **Restore** (or double-click the backup).
- Close the game first. Your current saves are backed up before anything is replaced, so nothing is lost.
- Want to see what will change first? **Compare...** lists new, changed and deleted files.
- Only want one or two files back? Press **Only some files...** in the restore window and tick them. The other saves stay as they are.

**6. A second copy somewhere else**
- Settings → **Second copy** → **Set up...** → **Choose folder...**. Pick a USB drive or a OneDrive / Google Drive folder.
- From now on every new backup is also copied there as a normal zip.
- **Cloud:** with the Google Drive, OneDrive or Dropbox app (or iCloud, Box, Nextcloud, pCloud), a button with its name shows under **Cloud**. Press it and the copies go into its folder; the app uploads them.
- **Without the cloud's app** (or MEGA, S3 and 70 more): this needs the free rclone program. Press **Install rclone**, then **Connect Google Drive** (signs in through the browser) or **Another cloud...**. Copies are made in a `cloud copies` folder next to the settings first, then rclone uploads them to a SaveVault folder in the cloud. Command line: `savevault mirror gdrive:SaveVault`.
- To lock the copies, type a password and press **Save password**. **Write the password down**: without it the copies can't be opened.
- If the drive was unplugged, plug it back in and press **Copy all backups now**.

**7. Make sure backups are fine**
- **Check** for one backup, **Check all** for a game, or Settings → **Check all games**.

**8. New PC or fresh Windows**
- **Before** reinstalling Windows press **Last hope** and pick a folder on a drive other than C:. It backs up every game, moves the backups there if they're on C:, and copies SaveVault itself with your settings. After the reinstall, open `SaveVault.exe` from that folder and press **Restore all**.
- Install SaveVault and choose the same backups folder (or import from the second copy with **Import .zip**).
- Press **Restore all**: every game gets its newest backup back where it reads it.

**9. More**
- **Grid** above My games shows tall Steam pictures.
- **Export newest...** copies a backup as a zip that opens anywhere, e.g. to give to a friend.
- Settings → **Language**: English or Arabic.

**10. Moving a souls game save to another Steam account**

Souls game saves are tied to a Steam ID: the save sits in a folder named after the account, and Elden Ring, Nightreign, Dark Souls III and Sekiro also write the ID inside the save file. A save moved to a friend or to your other account without changing the ID is refused by the game. SaveVault changes it for you: Settings → **Souls games** → **Steam ID...**.

*The person giving the save:*
1. Close the game. In SaveVault pick the game, press **Back up now**, then **Export newest...**.
2. Send the zip to the other person.

*The person getting the save:*
1. Turn off Steam Cloud for the game (Steam: right-click the game → Properties → General → Steam Cloud off), or it brings the old save back.
2. Start the game once and close it, so your account's folder exists.
3. In SaveVault press **Import .zip**, pick the file, pick the backup and press **Restore**. The save goes into its owner's account folder, so your own save isn't touched in this step.
4. Settings → **Souls games** → **Steam ID...**. It lists the Steam accounts on this PC, the folders that have saves, and which account each belongs to.
5. Pick the game, keep "Also change the ID inside the save" ticked, and press **Move to the signed-in account**. It only copies and never deletes; a save already in your folder is kept first as `..._before-move_<time>`. It checks the file's own checksums before changing anything and stops, changing nothing, if they don't match.
6. Start the game.

With only the save file (`ER0000.sl2`, `NR0000.sl2`, `DS30000.sl2`, `S0000.sl2`), press **Change the ID in a file...** and pick it, then put it in your account folder (e.g. `%APPDATA%\EldenRing\<your ID>`). A copy of the original is kept next to it.

Command line: `savevault souls` (the list), `savevault souls move EldenRing --swap` (more than one old folder: `--from <old ID>`), `savevault souls swap "D:\Saves\ER0000.sl2"`.

Changing the ID inside the file works for Elden Ring, Nightreign, Dark Souls III and Sekiro. Dark Souls II, Remastered and Armored Core 6 are only copied into the right folder (AC6's file format isn't known, so SaveVault doesn't touch it).

## Use / الاستعمال
Double-click `SaveVault.exe` for the window (built with [Slint](https://slint.dev)). `savevault-cli.exe` is the same thing from a terminal (no arguments = text menu):

```
savevault detect                            # every installed game with saves (database of 50,000+ games)
savevault detect --add                      # ...and add them all
savevault add "Silent Hill 2"               # any game by name, from the database
savevault db search "silent hill"
savevault db show "Cyberpunk 2077"          # where it keeps saves + what is on this PC
savevault db update                         # newest database
savevault add-root D:\MyGames                # extra install folder (Steam/Epic/GOG are found on their own)
savevault scan                              # guess save folders for games not in the database
savevault add "NieR" "%USERPROFILE%\Documents\My Games\NieR_Automata"
savevault backup NieR --note before-boss
savevault backup --all
savevault list
savevault restore NieR                      # newest backup, back to the save folder
savevault restore NieR --pick 2             # the one before it
savevault restore --file D:\x.zip --to D:\look   # just extract somewhere
savevault restore NieR --only SlotData_0.dat   # just this file (names as `diff` shows them)
savevault export NieR E:\USB --all
savevault import E:\USB\NieR_2026-12-02_15-31-11.zip
savevault prune NieR --keep 5
savevault set-dir D:\GameBackups
savevault set-keep 10
savevault set-keep-days 90                  # delete backups older than 90 days (the newest stays)
savevault watch on                          # back up each game right after it closes
savevault watch status
savevault running                           # which of your games are running now
savevault set-exe "My Game" D:\Games\MyGame\game.exe   # only for games added by folder
savevault set-plain true                    # full zips instead of snapshots
savevault check NieR                        # read every backup and make sure it restores (or --all)
savevault compare NieR 2 1                  # what changed between backup 2 and the newest
savevault compare NieR 1                    # ...or between the newest and the saves now
savevault mirror E:\SaveCopies --password "..."   # second copy of every new backup, locked
savevault mirror-all                        # copy the backups that aren't there yet
savevault mirror off
savevault last-hope D:\                     # before reinstalling Windows: back up all + copy SaveVault to D:\SaveVault
savevault hotkey true                       # Ctrl+Shift+F5 backs up the game you're playing
```

## Game database
Save locations for 50,000+ games come from the [Ludusavi manifest](https://github.com/mtkennerly/ludusavi-manifest), built from [PCGamingWiki](https://www.pcgamingwiki.com/). Steam games it has no save folder for are looked up in Steam's own cloud-save folder (`Steam\userdata\<user>\<appid>\remote`). It is downloaded on first use (about 18 MB) and kept as `games-db.json` next to the config. Database games are looked up fresh at every backup, can save in several places at once, and registry saves are included (as .reg files). Saves inside a game's install folder follow the game if it was reinstalled somewhere else.

## Emulators
SaveVault knows where these emulators keep their saves, on Windows and Linux (Flatpak too): PCSX2 (PS2), RPCS3 (PS3), shadPS4 (PS4), Eden, Yuzu, Suyu, Sudachi, Citron and Ryujinx (Switch), DuckStation (PS1), Dolphin (GameCube/Wii), PPSSPP (PSP), Cemu (Wii U), Azahar, Lime3DS and Citra (3DS), Xenia (Xbox 360), Vita3K (PS Vita), RetroArch, Flycast (Dreamcast) and Mupen64Plus (N64). ePSXe (PS1), Project64 (N64), Snes9x (SNES) and DeSmuME (DS) keep saves next to their program: add them with "Add by folder" on the emulator's folder. Installed ones show up in "Find my installed games" like any game; each emulator is one entry holding the saves of all its games. Only saves are taken, not installed games: 3DS game data and Xbox 360 updates/DLC are left out. Ryujinx also gets its save index (system save `8000000000000000`), without which restored saves don't show up in it.

A portable emulator in its own folder (RPCS3 always is on Windows): press "Add by folder" and pick the emulator's own folder. The save folder inside it is used, and the emulator counts as the game's program for backup-after-play. This needs both the emulator's program and a known save folder in it (`dev_hdd0\home`, `memcards`, `user\nand\user\save`...). Portable Ryujinx, Citra and Xenia aren't recognized this way (Ryujinx needs two folders): put them in a games folder (`D:\Games\Ryujinx`, `D:\Games\Citra`, `D:\Games\Xenia`) and "Find my installed games" finds them.

**Move saves to another emulator** (Settings → Emulators → Move saves..., or `savevault emu-move` to list and `savevault emu-move <from> <to>`): copies every game's save between Switch emulators (Yuzu, Eden, Suyu, Sudachi, Citron, Ryujinx, either way) or 3DS emulators (Citra, Lime3DS, Azahar). Saves go into the target's user profile; saves already there are first copied to `<backups folder>\Emulator moves\<time>\`. Ryujinx only takes saves of games already started in it once (it finds saves through its own index), and a Yuzu-family target needs a profile, made when you start any game in it once. Close both emulators first. Device saves (shared by all users) move too. With several profiles, the one with the most games is used; the window has a Profile row to pick another, and the command line takes `--from-profile` / `--to-profile` with the start of the profile's ID (the list shows them).

بالعربي: SaveVault يعرف وين تنحفظ سيفات هالمحاكيات بالويندوز واللينكس: PCSX2 و RPCS3 و shadPS4 و Eden و Yuzu و Suyu و Sudachi و Citron و Ryujinx و DuckStation و Dolphin و PPSSPP و Cemu و Azahar و Lime3DS و Citra و Xenia و Vita3K و RetroArch و Flycast و Mupen64Plus. و ePSXe و Project64 و Snes9x و DeSmuME يحفظون جنب البرنامج، فضيفهم بـ "ضيف بالمجلد" واختار مجلد المحاكي. المنصّب منها يطلع بـ "دوّر على ألعابي المنصّبة" مثل أي لعبة. إذا المحاكي پورتابل (مثل RPCS3)، دوس "ضيف بالمجلد" واختار مجلد المحاكي نفسه، وسيفاته تنلكه داخله.

**نقل السيفات لمحاكي ثاني:** الإعدادات ← المحاكيات ← انقل السيفات... ينسخ سيف كل لعبة بين محاكيات السويتش (Yuzu و Eden و Suyu و Sudachi و Citron و Ryujinx) أو محاكيات الـ 3DS (Citra و Lime3DS و Azahar). السيفات اللي جانت بالمحاكي الثاني تنحفظ أول بمجلد الباكابات. Ryujinx ياخذ بس سيفات الألعاب اللي اشتغلت بيه مرة، فشغّل اللعبة بيه مرة أول. وسد المحاكيين قبل النقل. سيفات الجهاز (المشتركة بين كل البروفايلات) تنتقل هم. إذا عندك أكثر من بروفايل، تكدر تختاره من سطر "البروفايل" بالنافذة.

## Browsers
Chrome, Edge, Brave, Opera, Opera GX, Vivaldi, Chromium and Firefox show up in "Find my installed games" as "<browser> (browser data)", like a game: bookmarks, history, saved passwords, cookies, extensions, open tabs and settings of every profile, not the cache. Restore puts them back (on a new PC or after reinstalling the browser); to move them into a different browser, use that browser's own import. Close the browser first: while it's open its files are locked, so a backup skips it, and "Back up when a game closes" backs it up when you close it. Edge often keeps running in the background (Settings → System → Startup boost off). Chromium browsers on Windows lock passwords and cookies to your Windows account, so those come back only on the same account; bookmarks, history and extensions go anywhere. Firefox passwords move anywhere.

بالعربي: المتصفحات (Chrome و Edge و Brave و Opera و Vivaldi و Firefox) تطلع بـ "دوّر على ألعابي المنصّبة" مثل لعبة: المفضلة والهستوري وكلمات السر والإضافات والتابات والإعدادات لكل البروفايلات. سد المتصفح قبل الباكاب أو الريستور. بالويندوز، كلمات سر Chrome و Edge و Brave ترجع بس على نفس حساب الويندوز، أما المفضلة والهستوري فتروح لأي مكان.

## Smaller, faster backups (snapshots)
New backups are snapshots (`.svb`): a small list of every save file and its hash. File contents are stored once in `<game>\data\` (gzip) and shared by all snapshots of that game, so a file that didn't change takes no space and isn't read again. Deleting or pruning backups also removes stored files nothing uses anymore. Export always writes a normal `.zip`. Old `.zip` backups keep working. Turn it off in Settings (or `set-plain true`) to get a full zip every time.

## Back up when a game closes
The "Back up when I close a game" checkbox starts a small helper (`SaveVault.exe --watch`, the icon next to the clock) and adds it to Windows startup (HKCU Run, "SaveVault Helper"). A game counts as running while a program inside its install folder runs. About 15 seconds after it closes, its saves are backed up (note "after-play") if they changed, and a notification shows. Right-click the icon to open SaveVault, back up now, pause, or close the helper. Log: `watch.log` next to the config. Games added by folder need their program picked ("Game program..."). Restore warns, and the command line refuses without `--force`, while the game is running.

## Window
Steam pictures of each game (cached in `covers\` next to the config), a list or grid view, search and sort in My games, a green dot on running games, and coloured tags on backups (automatic, after playing, quick key, before restore). Settings → Language switches between English and Arabic.

## Automatic backups
`savevault-cli auto on --hours 12` (or the checkbox in the window) adds a Windows Task Scheduler task, "SaveVault Auto Backup", that runs `SaveVault.exe --auto` every 12 hours with no window, even when SaveVault is closed. A run missed while the PC was off happens at the next start. Games whose saves haven't changed are skipped. Log: `auto.log` next to the config. `auto off` removes the task, `auto status` shows the last run.

## Backups folder on another drive
On first start SaveVault asks where backups go and suggests `X:\SaveVault Backups` on your other drives. A warning shows while backups sit on the Windows drive. Changing the folder can move the existing backups (`set-dir D:\Backups --move`).

## Second copy
Settings → Second copy (or `mirror <folder>`) picks a second folder, e.g. a USB drive or a OneDrive / Google Drive folder. Every new backup (by hand, automatic, after playing, quick key) is also written there as a normal `.zip` in `<folder>\<game>\`, so the saves survive if the backups drive dies. "Before restore" safety copies stay local. If the drive is unplugged the backup still works and the log says the copy failed; "Copy all backups now" (`mirror-all`) catches up. "Backups to keep" applies to the second copies too.

An optional password locks the second copies with AES-256 (standard WinZip AES, so 7-Zip and WinRAR open them with the password). The password is kept in the config protected by this Windows account (DPAPI); write it down, because without it the copies can't be opened. SaveVault uses it to import or restore locked copies. Copies made before a password was set stay unlocked.

## Check backups
"Check" on a backup, "Check all" for a game, or Settings → "Check all games" (`check --all`) reads every file back: snapshot files are unpacked and their blake3 hash compared with the one saved at backup time; zip files are read to the end so their CRC is checked. Broken or missing files are listed in the log.

## Compare
"Compare..." on a backup shows which save files are new, changed or deleted between it and the saves on this PC now, or any other backup of the game (older to newer, with sizes). Snapshots compare by their saved hashes; zips are read and hashed.

## Quick backup key
Settings → "Ctrl+Shift+F5 backs up the game I'm playing" (`hotkey true`). The helper next to the clock listens for the key, even inside a game, backs up the running games whose saves changed (note "quick"), plays a short Windows sound and shows a notification. If no game is seen running, it backs up every game whose saves changed. The helper runs while the hotkey or "Back up when I close a game" is on.

## Grid view
The "Grid" button above My games shows the games as tall Steam library pictures (`library_600x900.jpg`, cached in `covers\` as `<id>p.jpg`). Games without one show the wide picture or a letter. The choice is remembered.

## Online-only games
Games that are only played online (Fortnite, CS2, Valorant, Apex...) keep their progress on the game's servers, so SaveVault never backs them up: not by hand, not when the game closes, not with the quick key, not every few hours. A game counts as online-only when it's on the built-in list, or when its Steam page has "Multi-player" but not "Single-player". Until Steam has answered, a game is backed up as usual.

بالعربي: ألعاب الأونلاين بس (مثل Fortnite و CS2) ما ينسوّالها باكاب أبد، لأن تقدمها محفوظ بسيرفرات اللعبة.

## Updates
When a newer SaveVault is out, a bar at the top says so. On Windows, **Update** downloads it from GitHub and puts it in place: an installed copy runs the new Setup quietly and opens again; a portable copy swaps its two programs for the new ones (the old ones are renamed and deleted at the next start) and opens again. On Linux the button opens the release page.

بالعربي: لمن ينزل إصدار جديد يطلع شريط فوك. بالويندوز دوس **"حدّثه"**: ينزّل الإصدار الجديد ويحطه بمكان القديم ويفتح البرنامج مرة ثانية، سواء جان منصّب أو پورتابل. باللينكس الزر يفتح صفحة الإصدار.

## Linux
The packages install `savevault-gui` (the window, in the app menu) and `savevault` (command line):
- Debian, Ubuntu, Mint, Pop!_OS: `sudo apt install ./SaveVault-<version>-amd64.deb`
- Fedora: `sudo dnf install ./SaveVault-<version>-x86_64.rpm` (openSUSE Tumbleweed: `sudo zypper install ./SaveVault-<version>-x86_64.rpm`; Leap 15 is too old: the programs need glibc 2.35 or newer)
- Arch, CachyOS, Manjaro, EndeavourOS: `sudo pacman -U SaveVault-<version>-x86_64.pkg.tar.zst`

Any other distro: `SaveVault-linux-x86_64.tar.gz`, which has the same window (`SaveVault`) and command line (`savevault-cli`). Unpack it and run `./SaveVault`. Steam is found in `~/.steam/steam`, `~/.local/share/Steam` or the Flatpak folder, with all its libraries. Windows games played through Proton are found inside their Proton prefix (`steamapps/compatdata/<id>/pfx`), and native Linux games through their Linux save folders (`~/.local/share`, `~/.config`). Settings: `~/.config/SaveVault/config.toml`. Backups, snapshots, check, compare, second copy, restore all and last hope work the same. A backup made on Windows restores into the game's Proton prefix (`AppData`, `Documents`, `Saved Games`... of `steamuser`); start the game once through Steam first so the prefix exists.

On Linux:
- **Back up when I close a game** runs a small helper without an icon (`SaveVault --watch`), started at login by a systemd user service (`~/.config/systemd/user/savevault-helper.service`), so it also starts on Hyprland and other window managers; without systemd it uses `~/.config/autostart`. It finds Proton games through the `.exe` on wine's command line and shows notifications with `notify-send`. Log: `watch.log` next to the config.
- **Every few hours** is a systemd user timer (`~/.config/systemd/user/savevault-auto.timer`); `systemctl --user list-timers` shows it.
- **The second-copy password** is kept in the desktop keyring (GNOME Keyring, KWallet...) through `secret-tool` (package `libsecret-tools` on Debian/Ubuntu).
- **A quick key:** bind `savevault backup --running` to a key in your desktop (the `.tar.gz` calls it `savevault-cli`, with its full path); it backs up the game you are playing and shows a notification. A game added by folder needs `savevault set-exe` to be seen running.
  - Hyprland 0.55+: `hl.bind("CTRL + SHIFT + F5", hl.dsp.exec_cmd("savevault backup --running"))`; older: `bind = CTRL SHIFT, F5, exec, savevault backup --running`
  - GNOME: Settings, Keyboard, Custom Shortcuts. KDE: System Settings, Shortcuts, Add Command.
- **Hyprland and other window managers** also need a notification daemon (e.g. `mako`), a keyring (e.g. `gnome-keyring`) for the second-copy password, and `xdg-desktop-portal-gtk` for the folder picker. GNOME and KDE already have these.
- Windows only: the Ctrl+Shift+F5 quick key (Wayland doesn't let a program catch keys pressed in other windows) and registry saves.

بالعربي: نسخة لينكس بنفس النافذة. تلكه ألعاب ستيم اللي تشتغل بـ Proton وألعاب اللينكس الأصلية. الباكاب لمن تسد اللعبة، والباكاب كل كم ساعة، وكلمة السر كلها تشتغل باللينكس هم. الزر السريع المدمج بس للويندوز، وباللينكس تربط `savevault backup --running` بزر من إعدادات الواجهة. على Hyprland تحتاج هم برنامج إشعارات و keyring و `xdg-desktop-portal-gtk`.

## Restore all
"Restore all" (`restore --all`) puts every game's newest backup back where the game reads it. "before-restore" safety copies are never picked. Games that have backups in the folder but aren't in the list (new PC, fresh Windows) are added first.

## Safety
- Before a restore replaces anything, the current saves are backed up (`..._before-restore.zip`).
- A restore into the game's folder clears old files first so you get exactly the backup; `--merge` keeps extra files. `--to` never deletes anything.
- Paths are stored as `{DOCUMENTS}`, `{APPDATA}`, `{LOCALAPPDATA}`, `{LOCALLOW}`, `{SAVEDGAMES}`, `{HOME}`, so a backup from one PC restores to the right folder on another.
- Backups are normal zip files (`files/` + `savevault.json`); any zip tool opens them.
- Put an empty `savevault.toml` next to the exe for portable mode (settings live beside the exe, e.g. on a USB stick).
- Close the game before restoring.
- Registry keys under HKEY_LOCAL_MACHINE need SaveVault run as admin to restore.

Settings: `%APPDATA%\SaveVault\config.toml`. Backups: `Documents\SaveVault Backups` by default.

## Build
`cargo build --release` → `target\release\savevault-gui.exe` (window) and `target\release\savevault.exe` (command line). Copy them to `SaveVault.exe` and `savevault-cli.exe`.

Linux (e.g. Ubuntu, or WSL): install Rust and `libfontconfig1-dev libxkbcommon-dev libwayland-dev`, then the same `cargo build --release` gives `target/release/savevault-gui` and `target/release/savevault`.

GitHub Actions (`.github/workflows/build.yml`) builds and tests both on every push, and attaches the Windows zip and installer (Inno Setup, `installer/savevault.iss`) and the Linux tar.gz, .deb (cargo-deb), .rpm (cargo-generate-rpm) and Arch package (`installer/PKGBUILD`, built with makepkg in an Arch container) to each published release. Before that, the .rpm and the Arch package are installed in Fedora and Arch containers and checked.

## Roadmap / الخطة
What comes next (Android version, winget / AUR, code signing): [ROADMAP.md](ROADMAP.md).

الشي الجاي (نسخة الأندرويد، winget و AUR، توقيع البرنامج): [ROADMAP.md](ROADMAP.md).

## License
GPL-3.0-or-later (see `LICENSE`): use, change and share SaveVault freely; changed versions you share must stay open under the same license.

بالعربي: الرخصة GPL-3.0: تكدر تستعمل SaveVault وتغيّره وتنشره ببلاش، بس أي نسخة معدّلة تنشرها لازم تبقى مفتوحة بنفس الرخصة.
