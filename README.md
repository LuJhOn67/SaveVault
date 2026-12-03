# SaveVault

أداة تاخذ سيفات الألعاب وتسوي إلها باكاب (ملف zip)، تنقله لأي مكان (فلاشة، هارد ثاني، مجلد سحابي)، وترجعه لمكانه أو لحاسبة ثانية.
Back up game saves to zip files, move them anywhere, and restore them to where the game reads them, on this PC or another.

## Use / الاستعمال
Double-click `SaveVault.exe` for the window (built with [Slint](https://slint.dev)). `savevault-cli.exe` is the same thing from a terminal (no arguments = text menu):

```
savevault detect                            # every installed game with saves (database of 20,000+ games)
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
savevault export NieR E:\USB --all
savevault import E:\USB\NieR_2026-12-02_15-31-11.zip
savevault prune NieR --keep 5
savevault set-dir D:\GameBackups
savevault set-keep 10
savevault watch on                          # back up each game right after it closes
savevault watch status
savevault running                           # which of your games are running now
savevault set-exe "My Game" D:\Games\MyGame\game.exe   # only for games added by folder
savevault set-plain true                    # full zips instead of snapshots
```

## Game database
Save locations for 20,000+ games come from the [Ludusavi manifest](https://github.com/mtkennerly/ludusavi-manifest), built from [PCGamingWiki](https://www.pcgamingwiki.com/). It is downloaded on first use (about 18 MB) and kept as `games-db.json` next to the config. Database games are looked up fresh at every backup, can save in several places at once, and registry saves are included (as .reg files). Saves inside a game's install folder follow the game if it was reinstalled somewhere else.

## Smaller, faster backups (snapshots)
New backups are snapshots (`.svb`): a small list of every save file and its hash. File contents are stored once in `<game>\data\` (gzip) and shared by all snapshots of that game, so a file that didn't change takes no space and isn't read again. Deleting or pruning backups also removes stored files nothing uses anymore. Export always writes a normal `.zip`. Old `.zip` backups keep working. Turn it off in Settings (or `set-plain true`) to get a full zip every time.

## Back up when a game closes
The "Back up when I close a game" checkbox starts a small helper (`SaveVault.exe --watch`, the icon next to the clock) and adds it to Windows startup (HKCU Run, "SaveVault Helper"). A game counts as running while a program inside its install folder runs. About 15 seconds after it closes, its saves are backed up (note "after-play") if they changed, and a notification shows. Right-click the icon to open SaveVault, back up now, pause, or close the helper. Log: `watch.log` next to the config. Games added by folder need their program picked ("Game program..."). Restore warns, and the command line refuses without `--force`, while the game is running.

## Window
Steam pictures of each game (cached in `covers\` next to the config), search and sort in My games, a green dot on running games, and coloured tags on backups (automatic, after playing, before restore). Settings → Language switches between English and Arabic.

## Automatic backups
`savevault-cli auto on --hours 12` (or the checkbox in the window) adds a Windows Task Scheduler task, "SaveVault Auto Backup", that runs `SaveVault.exe --auto` every 12 hours with no window, even when SaveVault is closed. A run missed while the PC was off happens at the next start. Games whose saves haven't changed are skipped. Log: `auto.log` next to the config. `auto off` removes the task, `auto status` shows the last run.

## Backups folder on another drive
On first start SaveVault asks where backups go and suggests `X:\SaveVault Backups` on your other drives. A warning shows while backups sit on the Windows drive. Changing the folder can move the existing backups (`set-dir D:\Backups --move`).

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
