//! Web browsers: bookmarks, history, saved passwords, extensions and settings, backed up and
//! restored like a game's saves (each browser is one entry; every profile goes with it).
//! Not the cache. Chromium browsers on Windows lock passwords and cookies to the Windows account,
//! so those come back only on the same account; bookmarks, history and extensions go anywhere.

use crate::db::{Db, DbGame};

pub struct Browser {
    pub name: &'static str,
    /// Program file names that mean it's running (backup and restore wait for it to close).
    pub programs: &'static [&'static str],
    pub chromium: bool,
    /// Folders holding the profiles, in the database's format.
    pub roots: &'static [&'static str],
}

pub const BROWSERS: &[Browser] = &[
    Browser { name: "Google Chrome (browser data)", programs: &["chrome.exe", "chrome"], chromium: true, roots: &[
        "<winLocalAppData>/Google/Chrome/User Data", "<xdgConfig>/google-chrome", "<home>/.var/app/com.google.Chrome/config/google-chrome",
    ] },
    Browser { name: "Microsoft Edge (browser data)", programs: &["msedge.exe", "msedge"], chromium: true, roots: &[
        "<winLocalAppData>/Microsoft/Edge/User Data", "<xdgConfig>/microsoft-edge",
    ] },
    Browser { name: "Brave (browser data)", programs: &["brave.exe", "brave"], chromium: true, roots: &[
        "<winLocalAppData>/BraveSoftware/Brave-Browser/User Data", "<xdgConfig>/BraveSoftware/Brave-Browser",
        "<home>/.var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser",
    ] },
    Browser { name: "Opera (browser data)", programs: &["opera.exe", "opera"], chromium: true, roots: &[
        "<winAppData>/Opera Software/Opera Stable", "<xdgConfig>/opera",
    ] },
    Browser { name: "Opera GX (browser data)", programs: &["opera.exe"], chromium: true, roots: &["<winAppData>/Opera Software/Opera GX Stable"] },
    Browser { name: "Vivaldi (browser data)", programs: &["vivaldi.exe", "vivaldi-bin"], chromium: true, roots: &[
        "<winLocalAppData>/Vivaldi/User Data", "<xdgConfig>/vivaldi",
    ] },
    Browser { name: "Chromium (browser data)", programs: &["chrome.exe", "chromium"], chromium: true, roots: &[
        "<winLocalAppData>/Chromium/User Data", "<xdgConfig>/chromium",
    ] },
    Browser { name: "Firefox (browser data)", programs: &["firefox.exe", "firefox", "firefox-bin"], chromium: false, roots: &[
        "<winAppData>/Mozilla/Firefox/Profiles", "<home>/.mozilla/firefox",
        "<home>/.var/app/org.mozilla.firefox/.mozilla/firefox", "<home>/snap/firefox/common/.mozilla/firefox",
    ] },
];

/// What to take from each Chromium profile (Default, Profile 1...).
const CHROMIUM: &[&str] = &[
    "Bookmarks", "History", "Favicons", "Preferences", "Secure Preferences", "Login Data", "Web Data",
    "Shortcuts", "Top Sites", "Network/Cookies", "Extensions", "Local Extension Settings", "Sessions",
];
/// What to take from each Firefox profile.
const FIREFOX: &[&str] = &[
    "places.sqlite", "favicons.sqlite", "logins.json", "key4.db", "cookies.sqlite", "formhistory.sqlite",
    "permissions.sqlite", "prefs.js", "extensions.json", "extensions", "sessionstore.jsonlz4", "containers.json",
];

fn files(b: &Browser) -> Vec<String> {
    let mut v = vec![];
    for r in b.roots.iter().filter(|r| crate::db::here(r)) {
        if b.chromium {
            // The key that unlocks the profiles' passwords and cookies on this account.
            v.push(format!("{r}/Local State"));
            // Profiles are folders inside; Opera keeps its main profile in the root itself.
            for f in CHROMIUM {
                v.push(format!("{r}/*/{f}"));
                v.push(format!("{r}/{f}"));
            }
        } else {
            v.extend(FIREFOX.iter().map(|f| format!("{r}/*/{f}")));
        }
    }
    v
}

/// Adds the browsers to the database (once; a later run only fills in missing paths).
pub fn add_to(db: &mut Db) {
    for b in BROWSERS {
        let fs = files(b);
        match db.games.iter_mut().find(|g| g.name.eq_ignore_ascii_case(b.name)) {
            Some(g) => {
                for f in fs {
                    if !g.files.contains(&f) {
                        g.files.push(f);
                    }
                }
            }
            None => db.games.push(DbGame { name: b.name.into(), files: fs, registry: vec![], install_dirs: vec![], steam: None }),
        }
    }
}

/// The program names of a browser entry, if `name` is one.
pub fn programs(name: &str) -> &'static [&'static str] {
    BROWSERS.iter().find(|b| b.name.eq_ignore_ascii_case(name)).map(|b| b.programs).unwrap_or(&[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chromium_takes_profiles_and_key_not_cache() {
        let chrome = &BROWSERS[0];
        let f = files(chrome);
        let win = cfg!(windows);
        let root = if win { "<winLocalAppData>/Google/Chrome/User Data" } else { "<xdgConfig>/google-chrome" };
        assert!(f.contains(&format!("{root}/Local State")));
        assert!(f.contains(&format!("{root}/*/Bookmarks")));
        assert!(f.contains(&format!("{root}/*/Login Data")));
        assert!(!f.iter().any(|p| p.contains("Cache")));
        assert_eq!(programs("google chrome (browser data)"), &["chrome.exe", "chrome"]);
        assert!(programs("Elden Ring").is_empty());
    }
}
