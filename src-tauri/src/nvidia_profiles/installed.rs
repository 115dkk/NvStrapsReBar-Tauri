//! Read-only store discovery. No executable is opened or run, and a broken library never
//! prevents a different library (or the driver catalog) from loading.

use serde::Serialize;

use super::Journal;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub enum InstalledSource {
    Steam,
    Epic,
    Gog,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledGame {
    pub name: String,
    pub source: InstalledSource,
    /// File names in discovery order, without duplicates or paths.
    pub executables: Vec<String>,
}

#[cfg(not(windows))]
pub fn scan(_: &Journal) -> Vec<InstalledGame> {
    Vec::new()
}

#[cfg(windows)]
pub use stores::scan;

#[cfg(any(windows, test))]
mod stores {
    use std::{
        collections::{HashSet, VecDeque},
        fs,
        io::{self, Read},
        path::{Component, Path, PathBuf},
    };

    use serde::Deserialize;
    #[cfg(windows)]
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
    };

    use super::{InstalledGame, InstalledSource, Journal};

    const MAX_ENTRIES: usize = 2_000;
    const MAX_EXES: usize = 12;
    const MAX_DEPTH: usize = 3;

    #[cfg(windows)]
    pub fn scan(journal: &Journal) -> Vec<InstalledGame> {
        let mut games = Vec::new();
        let steam_root = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Valve\Steam")
            .and_then(|key| key.get_value::<String, _>("SteamPath"))
            .or_else(|_| {
                RegKey::predef(HKEY_LOCAL_MACHINE)
                    .open_subkey(r"SOFTWARE\WOW6432Node\Valve\Steam")
                    .and_then(|key| key.get_value("InstallPath"))
            });
        match steam_root {
            Ok(path) if Path::new(&path).is_absolute() => {
                steam(Path::new(&path), &mut games, journal)
            }
            Ok(_) => journal.warn("installed.steam", "invalid Steam install path"),
            Err(error) => journal.warn("installed.steam", error),
        }
        if let Some(data) = std::env::var_os("ProgramData") {
            epic(
                &PathBuf::from(data).join(r"Epic\EpicGamesLauncher\Data\Manifests"),
                &mut games,
                journal,
            );
        } else {
            journal.warn("installed.epic", "ProgramData not set");
        }
        let root =
            RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\WOW6432Node\GOG.com\Games");
        match root {
            Ok(root) => gog(&root, &mut games, journal),
            Err(error) => journal.warn("installed.gog", error),
        }
        finish(&mut games);
        journal.info("installed.done", format_args!("games={}", games.len()));
        games
    }

    /// File names that say nothing about which game they belong to.
    const GENERIC_PROGRAMS: [&str; 10] = [
        "game.exe",
        "launcher.exe",
        "start.exe",
        "play.exe",
        "app.exe",
        "main.exe",
        "client.exe",
        "run.exe",
        "nw.exe",
        "player.exe",
    ];

    fn finish(games: &mut Vec<InstalledGame>) {
        // A driver profile applies to every program with a listed file name. A name that two
        // installed games use, or a generic one, would turn the setting on for the wrong game,
        // so it goes into no list. A game left without a program is not listed; the user can
        // still add it by choosing its file.
        let mut owners = std::collections::HashMap::<String, HashSet<String>>::new();
        for game in games.iter() {
            for app in &game.executables {
                owners
                    .entry(app.to_lowercase())
                    .or_default()
                    .insert(game.name.to_lowercase());
            }
        }
        for game in games.iter_mut() {
            game.executables.retain(|app| {
                let name = app.to_lowercase();
                owners[&name].len() == 1 && !GENERIC_PROGRAMS.contains(&name.as_str())
            });
        }
        games.retain(|game| !game.executables.is_empty());
        let mut seen = HashSet::new();
        games.retain(|game| {
            let mut names: Vec<_> = game
                .executables
                .iter()
                .map(|app| app.to_lowercase())
                .collect();
            names.sort();
            seen.insert((game.name.to_lowercase(), names))
        });
        games.sort_by_cached_key(|game| game.name.to_lowercase());
    }

    /// Programs many games ship a copy of. A profile that named one of them would apply to
    /// every other program with that file name, so they never go into a game's list.
    const SHARED_PROGRAMS: [&str; 14] = [
        "java.exe",
        "javaw.exe",
        "javaws.exe",
        "python.exe",
        "pythonw.exe",
        "node.exe",
        "cmd.exe",
        "powershell.exe",
        "pwsh.exe",
        "dotnet.exe",
        "mono.exe",
        "love.exe",
        "nw.exe",
        "electron.exe",
    ];

    /// Folders that hold a bundled runtime or its installers, not the game.
    fn runtime_folder(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        ["jre", "jdk", "java", "python", "dotnet", "directx"]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
            || ["redist", "prerequisite", "commonredist"]
                .iter()
                .any(|token| lower.contains(token))
    }

    fn executable(path: &str) -> Option<&str> {
        let name = path.rsplit(['/', '\\']).next()?;
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".exe")
            || lower.len() == 4
            || name.contains('\0')
            || name.encode_utf16().count() > 255
            || [
                "unins",
                "unitycrashhandler",
                "crashreport",
                "crashpad",
                "vc_redist",
                "vcredist",
                "dxsetup",
                "dotnet",
                "easyanticheat",
                "beservice",
                "quicksfv",
                "7z",
            ]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
            || ["setup", "install", "redist"]
                .iter()
                .any(|token| lower.contains(token))
            || matches!(lower.as_str(), "notification_helper.exe" | "createdump.exe")
            || SHARED_PROGRAMS.contains(&lower.as_str())
        {
            return None;
        }
        Some(name)
    }

    fn single_game(name: String, source: InstalledSource, path: &str) -> Option<InstalledGame> {
        let app = executable(path)?;
        (!name.trim().is_empty()).then(|| InstalledGame {
            name,
            source,
            executables: vec![app.into()],
        })
    }

    fn entries(path: &Path, journal: &Journal) -> impl Iterator<Item = io::Result<fs::DirEntry>> {
        fs::read_dir(path)
            .inspect_err(|error| {
                journal.warn(
                    "installed.directory",
                    format_args!("{}: {error}", path.display()),
                )
            })
            .into_iter()
            .flatten()
            .inspect(|item| {
                if let Err(error) = item {
                    journal.warn(
                        "installed.entry",
                        format_args!("{}: {error}", path.display()),
                    );
                }
            })
    }

    fn manifest(path: &Path, journal: &Journal) -> Option<String> {
        const LIMIT: u64 = 4 * 1024 * 1024;
        let read = || -> io::Result<String> {
            let mut text = String::new();
            fs::File::open(path)?
                .take(LIMIT + 1)
                .read_to_string(&mut text)?;
            if text.len() as u64 > LIMIT {
                return Err(io::Error::other("manifest larger than 4 MiB"));
            }
            Ok(text)
        };
        read()
            .inspect_err(|error| {
                journal.warn(
                    "installed.manifest",
                    format_args!("{}: {error}", path.display()),
                )
            })
            .ok()
    }

    /// Steam's quoted scalar pairs. A brace terminates a pending key (a nested object),
    /// so a section name is never mistaken for the key of the first value inside it.
    fn vdf(text: &str) -> impl Iterator<Item = (String, String)> + '_ {
        let mut chars = text.chars().peekable();
        std::iter::from_fn(move || {
            let mut key = None;
            loop {
                match chars.next()? {
                    '{' | '}' => key = None,
                    '/' if chars.peek() == Some(&'/') => {
                        chars.by_ref().take_while(|c| *c != '\n').for_each(drop);
                    }
                    '"' => {
                        let mut word = String::new();
                        loop {
                            match chars.next()? {
                                '"' => break,
                                '\\' if matches!(chars.peek(), Some('\\' | '"')) => {
                                    word.push(chars.next()?)
                                }
                                c => word.push(c),
                            }
                        }
                        if let Some(key) = key {
                            return Some((key, word));
                        }
                        key = Some(word);
                    }
                    _ => {}
                }
            }
        })
    }

    fn steam(root: &Path, games: &mut Vec<InstalledGame>, journal: &Journal) {
        // SteamPath often uses forward slashes and different casing from libraryfolders.vdf.
        let library_key = |path: &Path| {
            path.to_string_lossy()
                .replace('\\', "/")
                .trim_end_matches('/')
                .to_lowercase()
        };
        let mut seen = HashSet::from([library_key(root)]);
        let mut libraries = vec![root.to_path_buf()];
        if let Some(text) = manifest(&root.join("steamapps/libraryfolders.vdf"), journal) {
            for (key, value) in vdf(&text) {
                let path = PathBuf::from(value);
                if key.eq_ignore_ascii_case("path")
                    && path.is_absolute()
                    && seen.insert(library_key(&path))
                {
                    libraries.push(path);
                }
            }
        }
        for library in libraries {
            let apps = library.join("steamapps");
            for entry in entries(&apps, journal).flatten() {
                let file = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if !file.starts_with("appmanifest_")
                    || !file.ends_with(".acf")
                    || file == "appmanifest_228980.acf"
                {
                    continue;
                }
                let Some(text) = manifest(&entry.path(), journal) else {
                    continue;
                };
                let (mut name, mut dir) = (String::new(), String::new());
                let mut tool = false;
                for (key, value) in vdf(&text) {
                    match key.to_ascii_lowercase().as_str() {
                        "name" if name.is_empty() => name = value,
                        "installdir" if dir.is_empty() => dir = value,
                        "appid" if value == "228980" => tool = true,
                        _ => {}
                    }
                }
                if tool || name.starts_with("Proton ") || name.starts_with("Steam Linux Runtime") {
                    continue;
                }
                // An appmanifest may only point below this library's common directory.
                if name.trim().is_empty()
                    || dir.is_empty()
                    || !Path::new(&dir)
                        .components()
                        .all(|part| matches!(part, Component::Normal(_)))
                {
                    journal.warn("installed.steam", format_args!("invalid manifest {file}"));
                    continue;
                }
                let executables =
                    steam_executables(&apps.join("common").join(dir), journal, MAX_ENTRIES);
                if !executables.is_empty() {
                    games.push(InstalledGame {
                        name,
                        source: InstalledSource::Steam,
                        executables,
                    });
                }
            }
        }
    }

    // Breadth first: inspect the game directory before busy asset subdirectories consume the budget.
    fn steam_executables(root: &Path, journal: &Journal, mut remaining: usize) -> Vec<String> {
        let mut queue = VecDeque::from([(root.to_path_buf(), 0)]);
        let mut names = Vec::new();
        let mut seen = HashSet::new();
        while let Some((path, depth)) = queue.pop_front() {
            if remaining == 0 {
                break;
            }
            for entry in entries(&path, journal).take(remaining) {
                remaining -= 1;
                let Ok(entry) = entry else { continue };
                let Ok(kind) = entry
                    .file_type()
                    .inspect_err(|error| journal.warn("installed.entry", error))
                else {
                    continue;
                };
                if kind.is_dir() {
                    if depth < MAX_DEPTH && !entry.file_name().to_str().is_some_and(runtime_folder)
                    {
                        queue.push_back((entry.path(), depth + 1));
                    }
                } else if kind.is_file()
                    && let Some(file) = entry.file_name().to_str().and_then(executable)
                    && seen.insert(file.to_lowercase())
                {
                    names.push(file.to_owned());
                    if names.len() == MAX_EXES {
                        return names;
                    }
                }
            }
        }
        names
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct EpicManifest {
        display_name: String,
        install_location: PathBuf,
        launch_executable: String,
    }

    fn epic(root: &Path, games: &mut Vec<InstalledGame>, journal: &Journal) {
        for entry in entries(root, journal).flatten() {
            let path = entry.path();
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("item"))
            {
                continue;
            }
            let Some(text) = manifest(&path, journal) else {
                continue;
            };
            match serde_json::from_str::<EpicManifest>(text.trim_start_matches('\u{feff}')) {
                Ok(item) if item.install_location.is_dir() => games.extend(single_game(
                    item.display_name,
                    InstalledSource::Epic,
                    &item.launch_executable,
                )),
                Ok(_) => {}
                Err(error) => journal.warn(
                    "installed.epic",
                    format_args!("{}: {error}", path.display()),
                ),
            }
        }
    }

    #[cfg(windows)]
    fn gog(root: &RegKey, games: &mut Vec<InstalledGame>, journal: &Journal) {
        let read = |id: String| -> io::Result<Option<InstalledGame>> {
            let game = root.open_subkey(id)?;
            match game.get_value::<String, _>("dependsOn") {
                Ok(value) if !value.is_empty() => return Ok(None),
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
            let exe: String = game.get_value("exe")?;
            Ok(single_game(
                game.get_value("gameName")?,
                InstalledSource::Gog,
                &exe,
            ))
        };
        for result in root.enum_keys() {
            match result.and_then(read) {
                Ok(game) => games.extend(game),
                Err(error) => journal.warn("installed.gog", error),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::nvidia_profiles::tests::TestDirectory;

        #[test]
        fn steam_reads_two_libraries_escaped_paths_and_app_manifests() {
            let paths: Vec<_> = vdf(
                r#""libraryfolders" { "0" { "path" "C:\\Steam" } "1" { "path" "D:\\My Games" } }"#,
            )
            .collect();
            assert_eq!(
                paths,
                [
                    ("path".into(), r"C:\Steam".into()),
                    ("path".into(), r"D:\My Games".into())
                ]
            );
            let tmp = TestDirectory::new();
            let root = &tmp.0;
            let other = root.join("other");
            fs::create_dir_all(root.join("steamapps")).unwrap();
            fs::write(
                root.join("steamapps/libraryfolders.vdf"),
                format!(
                    r#""path" "{}" "path" "{}""#,
                    root.display(),
                    other.display()
                ),
            )
            .unwrap();
            let apps = other.join("steamapps");
            let dir = apps.join("common/ChronoArk");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("ChronoArk.exe"), []).unwrap();
            fs::write(dir.join("UnityCrashHandler64.exe"), []).unwrap();
            for (id, title) in [
                (1, "Chrono Ark"),
                (228980, "Tool"),
                (3, "Proton 9"),
                (4, "Steam Linux Runtime test"),
            ] {
                fs::write(
                    apps.join(format!("appmanifest_{id}.acf")),
                    format!(r#""AppState" {{ "name" "{title}" "installdir" "ChronoArk" }}"#),
                )
                .unwrap();
            }
            let mut games = Vec::new();
            steam(root, &mut games, &Journal::memory());
            assert_eq!(
                games,
                [InstalledGame {
                    name: "Chrono Ark".into(),
                    source: InstalledSource::Steam,
                    executables: vec!["ChronoArk.exe".into()]
                }]
            );
        }

        #[test]
        fn skips_helpers_and_deduplicates_across_stores() {
            for file in [
                "unins000.exe",
                "UnityCrashHandler.exe",
                "CrashReporter.exe",
                "crashpad.exe",
                "vc_redist64.exe",
                "vcredist.exe",
                "DXSETUP.exe",
                "dotnet.exe",
                "EasyAntiCheat.exe",
                "BEService.exe",
                "QuickSFV.exe",
                "7z.exe",
                "MyInstaller.exe",
                "UE4PrereqSetup_x64.exe",
                "UEPrereqSetup_x64.exe",
                "OtherRedist.exe",
                "notification_helper.exe",
                "createdump.exe",
                "game.dll",
            ] {
                assert!(executable(file).is_none(), "{file}");
            }
            let mut games = vec![
                single_game("Zulu".into(), InstalledSource::Gog, r"C:\Game\Zulu.EXE").unwrap(),
                single_game("alpha".into(), InstalledSource::Epic, "Bin/alpha.exe").unwrap(),
                single_game("Zulu".into(), InstalledSource::Steam, "zulu.exe").unwrap(),
            ];
            finish(&mut games);
            assert_eq!(games.len(), 2);
            assert_eq!(games[0].name, "alpha");
            assert_eq!(games[1].executables, ["Zulu.EXE"]);
        }

        #[test]
        fn program_names_shared_by_two_games_or_generic_go_into_no_list() {
            let game = |name: &str, apps: &[&str]| InstalledGame {
                name: name.into(),
                source: InstalledSource::Steam,
                executables: apps.iter().map(|app| (*app).into()).collect(),
            };
            let mut games = vec![
                game("Changed", &["Game.exe"]),
                game("Changed-special", &["game.exe", "Special.exe"]),
                game("One", &["one.exe", "dowser.exe"]),
                game("Two", &["two.exe", "Dowser.exe"]),
                game("Same store twice", &["twice.exe"]),
                game("same store twice", &["Twice.exe"]),
            ];
            finish(&mut games);
            let listed: Vec<_> = games
                .iter()
                .map(|game| (game.name.as_str(), game.executables.clone()))
                .collect();
            assert_eq!(
                listed,
                [
                    ("Changed-special", vec!["Special.exe".to_owned()]),
                    ("One", vec!["one.exe".to_owned()]),
                    ("Same store twice", vec!["twice.exe".to_owned()]),
                    ("Two", vec!["two.exe".to_owned()]),
                ]
            );
        }

        #[test]
        fn bundled_runtimes_and_shared_programs_are_left_out() {
            let directory = TestDirectory::new();
            let root = &directory.0;
            let log = Journal::memory();
            for path in ["jre/bin", "_CommonRedist/vcredist", "game"] {
                fs::create_dir_all(root.join(path)).unwrap();
            }
            for path in [
                "SlayTheSpire.exe",
                "jre/bin/keytool.exe",
                "_CommonRedist/vcredist/tool.exe",
                "game/javaw.exe",
                "game/Python.exe",
                "game/real.exe",
            ] {
                fs::write(root.join(path), b"").unwrap();
            }
            let mut found = steam_executables(root, &log, MAX_ENTRIES);
            found.sort();
            assert_eq!(found, ["SlayTheSpire.exe", "real.exe"]);
        }

        #[test]
        fn bounds_depth_entries_and_executables_across_directories() {
            let tmp = TestDirectory::new();
            let root = &tmp.0;
            let log = Journal::memory();
            fs::create_dir_all(root.join("a/b/c/d")).unwrap();
            fs::write(root.join("a/b/c/d/too-deep.exe"), []).unwrap();
            fs::write(root.join("a/b/c/ok.exe"), []).unwrap();
            assert!(steam_executables(root, &log, 3).is_empty());
            assert_eq!(steam_executables(root, &log, MAX_ENTRIES), ["ok.exe"]);
            fs::write(root.join("OK.EXE"), []).unwrap();
            assert_eq!(steam_executables(root, &log, MAX_ENTRIES), ["OK.EXE"]);
            for n in 0..20 {
                fs::write(root.join(format!("{n}.exe")), []).unwrap();
            }
            assert_eq!(steam_executables(root, &log, MAX_ENTRIES).len(), 12);
        }

        #[test]
        fn epic_ignores_missing_installs_and_logs_missing_sources() {
            let tmp = TestDirectory::new();
            let mut games = Vec::new();
            let journal = Journal::memory();
            epic(&tmp.0, &mut games, &journal);
            assert!(games.is_empty());
            assert!(
                journal
                    .lines()
                    .iter()
                    .any(|line| line.contains("installed.directory"))
            );
            fs::create_dir_all(&tmp.0).unwrap();
            for location in [tmp.0.clone(), tmp.0.join("missing")] {
                let item = serde_json::json!({"DisplayName":"Game", "InstallLocation":location, "LaunchExecutable":r"bin\Game.exe"});
                fs::write(
                    tmp.0.join(format!("{}.item", location.exists())),
                    item.to_string(),
                )
                .unwrap();
            }
            epic(&tmp.0, &mut games, &journal);
            assert_eq!(games.len(), 1);
            assert_eq!(games[0].executables, ["Game.exe"]);
        }
    }
}
