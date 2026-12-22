# Roadmap / الخطة

## بالعربي

### نسخة الأندرويد
SaveVault على التلفون: باكاب ورجوع لسيفات المحاكيات وألعاب الأندرويد والبورتات، ونقلها بين التلفون والحاسبة.

**شنو يوصل له، حسب صلاحيات التلفون:**
| الصلاحية | يوصل لـ | أمثلة |
|---|---|---|
| "كل الملفات" (عادي، بدون شي إضافي) | ذاكرة التلفون المشتركة (`/sdcard`) | محاكيات تخلي السيفات بمجلد تختاره إنت |
| Shizuku (بدون روت) | يضيف `Android/data/<الحزمة>` | محاكيات وبورتات تحفظ بمجلدها بـ `Android/data` |
| روت | يضيف `/data/data/<الحزمة>` | أغلب ألعاب الأندرويد العادية، والتطبيقات اللي تحفظ بمجلدها الخاص |

يا محاكي بيا صف، تحدده المرحلة 2 من كود كل محاكي.

**شلون ينبني:**
- محرك SaveVault نفسه (Rust) ينبني للأندرويد كبرنامج سطر أوامر، وفوكه واجهة صغيرة بـ Kotlin.
- نفس المحرك يشتغل بثلاث طرق: صلاحية التطبيق، أو عن طريق Shizuku، أو بالروت.
- قاعدة بيانات ألعاب الحاسبة (50,000 لعبة) ما تنحط بالأندرويد. التطبيق يقرا الألعاب المنصّبة بالتلفون، ويعرض مجلدات كل لعبة اللي يكدر يوصلها، ووياها زر "باكاب مخصص".

**المراحل:**
1. **الأساس:** المحرك ينبني للأندرويد (NDK)، ويتجرب على محاكي أندرويد: باكاب ومسح ورجوع لمجلد بـ `/sdcard`، ومجلد `Android/data` بـ Shizuku، ومجلد `/data/data` بالروت. والتأكد إن اللعبة تفتح السيف بعد الرجوع.
2. **المحاكيات:** جدول لمحاكيات الأندرويد، وأسماء حزمها وأماكن سيفاتها مأخوذة من كود كل مشروع، مو من الذاكرة.
3. **ألعاب الأندرويد والبورتات:** قائمة الألعاب المنصّبة، وباكاب لمجلداتها حسب الصلاحية.
4. **الواجهة:** تطبيق Kotlin، فيه زر صلاحية "كل الملفات"، وربط Shizuku، وكشف الروت.
5. **النقل بين التلفون والحاسبة:** نفس فكرة "نقل السيفات بين المحاكيات"، بس من محاكي بالحاسبة لمحاكي بالتلفون. مثلاً PCSX2 لـ NetherSX2، أو Yuzu لـ Eden، عن طريق الكلاود أو الكيبل.
6. **إصدار:** APK على GitHub ويا كل إصدار.

**مخاطر لازم ننتبهلها:**
- الأندرويد يخفي برامج التطبيقات الثانية، فما نكدر نعرف إذا اللعبة مفتوحة إلا بـ Shizuku أو الروت. وبدونهن نطلب منك تأكد إنها مسدودة.
- بالروت، بعد الرجوع لازم نرجّع ملكية الملفات للعبة (`chown` و `restorecon`)، وإلا اللعبة ما تكدر تقرا سيفها.
- الرجوع ينحسب ناجح بس إذا اللعبة فتحت السيف، مو بس إذا الملفات انكتبت.

### مؤجلة
- **winget للويندوز و AUR لـ Arch/CachyOS.**
- **توقيع البرنامج (SignPath):** حتى Defender ما يلزمه. يحتاج تشغيل التحقق بخطوتين (2FA) بـ GitHub، والتقديم بـ signpath.org.

---

## English

### Android version
SaveVault on the phone: back up and restore saves of emulators, Android games and Android ports, and move them between phone and PC.

**What it can reach, by phone access:**
| Access | Reaches | Examples |
|---|---|---|
| "All files" (plain) | shared storage (`/sdcard`) | emulators with a user-picked save folder |
| Shizuku (no root) | adds `Android/data/<package>` | emulators and ports saving in their `Android/data` folder |
| Root | adds `/data/data/<package>` | most normal Android games, and apps saving in their private folder |

Which emulator falls in which row is settled in stage 2, from each emulator's source.

**How it is built:**
- The SaveVault engine (Rust) is built for Android as its command-line program, with a small Kotlin UI on top.
- The same engine runs three ways: as the app, through Shizuku, or as root.
- The 50,000-game PC database is not shipped on Android. The app lists the phone's installed games, offers each one's reachable folders, and keeps the custom-backup button.

**Stages:**
1. **Base:** the engine builds for Android (NDK) and is tested on an Android emulator: back up, delete and restore a `/sdcard` folder, an `Android/data` folder through Shizuku and a `/data/data` folder as root, and check the game opens its save after the restore.
2. **Emulators:** a table of Android emulators, with package names and save folders taken from each project's source, not from memory.
3. **Android games and ports:** the installed-games list and backups of their folders per access level.
4. **UI:** Kotlin app with the "All files" permission, Shizuku link and root detection.
5. **Phone ↔ PC:** like "move saves between emulators", from a PC emulator to a phone one (PCSX2 to NetherSX2, Yuzu to Eden), through the cloud copy or a cable.
6. **Release:** an APK on GitHub with every release.

**Risks:**
- Android hides other apps' processes: whether a game is open is known only through Shizuku or root; without them the user confirms it is closed.
- As root, a restore must give the files back to the game (`chown`, `restorecon`), or it cannot read its save.
- A restore counts as done only when the game loads the save, not when the files exist.

### Later
- **winget (Windows) and AUR (Arch / CachyOS).**
- **Code signing (SignPath)** so Defender stops flagging it: needs GitHub two-factor authentication and an application at signpath.org.
