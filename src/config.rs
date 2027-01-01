use crate::{
    btop,
    theme::{Background, TerminalColors, Theme, light, presets},
};
use std::{
    env, fs,
    io::{self, Write},
    ops::Range,
    path::{Path, PathBuf},
};
use toml_parser::{
    Source,
    decoder::ScalarKind,
    parser::{self, EventKind::*, RecursionGuard},
};

#[cfg(unix)]
fn account_home(uid: Option<u32>, user: Option<&str>) -> Option<(u32, PathBuf)> {
    use std::os::unix::ffi::OsStrExt;
    let mut data = vec![0; 16384];
    let mut entry = std::mem::MaybeUninit::uninit();
    let mut result = std::ptr::null_mut();
    // The returned pw_dir borrows data. Copy it before releasing the buffer.
    unsafe {
        let status = if let Some(id) = uid {
            libc::getpwuid_r(
                id,
                entry.as_mut_ptr(),
                data.as_mut_ptr(),
                data.len(),
                &mut result,
            )
        } else {
            let name = std::ffi::CString::new(user?).ok()?;
            libc::getpwnam_r(
                name.as_ptr(),
                entry.as_mut_ptr(),
                data.as_mut_ptr(),
                data.len(),
                &mut result,
            )
        };
        if status != 0 || result.is_null() || (*result).pw_dir.is_null() {
            return None;
        }
        let home = PathBuf::from(std::ffi::OsStr::from_bytes(
            std::ffi::CStr::from_ptr((*result).pw_dir).to_bytes(),
        ));
        home.is_absolute().then_some(((*result).pw_uid, home))
    }
}

fn directory() -> Option<PathBuf> {
    let path = |key| {
        env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let root = if cfg!(windows) {
        path("APPDATA")
    } else {
        path("XDG_CONFIG_HOME").or_else(|| env::home_dir().map(|d| d.join(".config")))
    };
    root.map(|root| root.join("mintop"))
}

#[derive(Default)]
struct Settings {
    theme: Option<String>,
    background: Background,
    broken: bool,
    values: Vec<(String, Range<usize>)>,
}

impl Settings {
    fn parse(input: &str) -> Self {
        let mut settings = Self::default();
        let source = Source::new(input);
        let tokens = source.lex().collect::<Vec<_>>();
        let mut events = Vec::new();
        let mut error = None;
        parser::parse_document(
            &tokens,
            &mut RecursionGuard::new(&mut events, 64),
            &mut error,
        );
        settings.broken = error.is_some();
        events.retain(|e| !matches!(e.kind(), Whitespace | Comment));
        for line in events.split(|e| e.kind() == Newline) {
            let [key, eq, rest @ ..] = line else { continue };
            if matches!(key.kind(), StdTableOpen | ArrayTableOpen) {
                break;
            }
            if key.kind() != SimpleKey || eq.kind() != KeyValSep {
                continue;
            }
            let mut name = String::new();
            source.get(key).unwrap().decode_key(&mut name, &mut ());
            if name != "theme" && name != "background" {
                continue;
            }

            let start = rest.first().map_or(eq.span().end(), |e| e.span().start());
            let end = rest.last().map_or(start, |e| e.span().end());
            if settings.values.iter().any(|(k, _)| *k == name) {
                settings.broken = true;
            }
            settings.values.push((name.clone(), start..end));
            let mut value = String::new();
            let mut invalid = None;
            if let [v] = rest
                && v.kind() == Scalar
                && source
                    .get(v)
                    .unwrap()
                    .decode_scalar(&mut value, &mut invalid)
                    == ScalarKind::String
                && invalid.is_none()
            {
                match (name.as_str(), value.as_str()) {
                    ("theme", _) => settings.theme = Some(value),
                    (_, "auto") => settings.background = Background::Auto,
                    (_, "on") => settings.background = Background::On,
                    (_, "off") => settings.background = Background::Off,
                    _ => settings.broken = true,
                }
            } else {
                settings.broken = true;
            }
        }
        settings
    }

    fn update(mut input: String, theme: &str, mode: Background) -> String {
        let settings = Self::parse(&input);
        let newline = if input.contains("\r\n") { "\r\n" } else { "\n" };
        let mut missing = String::new();
        let mut values = [("theme", theme), ("background", mode.name())];
        for (key, range) in settings.values.into_iter().rev() {
            if let Some((name, value)) = values.iter_mut().find(|(k, _)| *k == key) {
                input.replace_range(range, &quoted(value));
                *name = "";
            }
        }
        for (name, value) in values {
            if !name.is_empty() {
                missing.push_str(&format!("{name} = {}{newline}", quoted(value)));
            }
        }
        input.insert_str(0, &missing);
        input
    }
}

fn quoted(value: &str) -> String {
    let mut s = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            c if c.is_control() => s.push_str(&format!("\\u{:04X}", c as u32)),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn save(path: &Path, name: &str, mode: Background) -> io::Result<()> {
    let data = Settings::update(read(path)?.unwrap_or_default(), name, mode);
    fs::create_dir_all(path.parent().unwrap())?;
    let path = if path.is_symlink() {
        path.canonicalize()?
    } else {
        path.to_owned()
    };
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&temp)?;
    let result = (|| {
        if let Ok(old) = path.metadata() {
            file.set_permissions(old.permissions())?;
        }
        file.write_all(data.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

pub struct Appearance {
    pub themes: Vec<(String, Theme)>,
    pub index: usize,
    pub mode: Background,
    pub active: Theme,
    pub transparent: bool,
    pub warning: String,
    automatic: bool,
    original: Option<(usize, Background, bool)>,
    terminal: TerminalColors,
    path: Option<PathBuf>,
    pub borrowed: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self::new(&TerminalColors::default())
    }
}

impl Appearance {
    fn new(term: &TerminalColors) -> Self {
        let themes = presets(term);
        let index = usize::from(term.bg.is_some_and(light));
        Self {
            active: themes[index].1,
            themes,
            index,
            mode: Background::Auto,
            original: None,
            terminal: *term,
            path: None,
            borrowed: false,
            transparent: false,
            warning: String::new(),
            automatic: true,
        }
    }

    pub fn load(term: &TerminalColors) -> Self {
        #[cfg(unix)]
        if crate::actions::privileged()
            && (env::var_os("SUDO_UID").is_some()
                || env::var_os("DOAS_USER").is_some()
                || env::var_os("SUDO_USER").is_some())
        {
            let Some((_, root)) = account_home(Some(0), None) else {
                return Self::from_dir(term, None);
            };
            let uid = env::var("SUDO_UID").ok().and_then(|s| s.parse().ok());
            let caller = env::var("DOAS_USER")
                .or_else(|_| env::var("SUDO_USER"))
                .ok();
            let settings = |p: PathBuf| {
                let base = env::var_os("XDG_CONFIG_HOME")
                    .map(PathBuf::from)
                    .filter(|path| {
                        path.starts_with(&p)
                            && !path
                                .components()
                                .any(|c| c == std::path::Component::ParentDir)
                    })
                    .unwrap_or_else(|| p.join(".config"));
                base.join("mintop")
            };
            let home = account_home(uid, caller.as_deref())
                .filter(|(id, _)| *id != 0)
                .map(|(_, p)| settings(p));
            let root = root.canonicalize().unwrap_or(root);
            return Self::elevated(term, settings(root), home);
        }
        Self::from_dir(term, directory())
    }

    #[cfg(unix)]
    fn elevated(term: &TerminalColors, root: PathBuf, caller: Option<PathBuf>) -> Self {
        if matches!(root.join("config.toml").try_exists(), Ok(false))
            && let Some(dir) = caller
            && dir.join("config.toml").is_file()
        {
            let mut a = Self::from_dir(term, Some(dir));
            a.borrowed = true;
            return a;
        }
        let linked =
            root.ancestors().any(Path::is_symlink) || root.join("config.toml").is_symlink();
        let mut a = Self::from_dir(term, Some(root));
        a.borrowed = linked;
        a
    }

    pub fn from_dir(term: &TerminalColors, dir: Option<PathBuf>) -> Self {
        let mut a = Self::new(term);
        if let Some(dir) = dir {
            btop::load(&dir.join("themes"), term, &mut a.themes, &mut a.warning);
            let path = dir.join("config.toml");
            match read(&path) {
                Ok(Some(data)) => {
                    let settings = Settings::parse(&data);
                    if settings.broken {
                        a.warning = "Check config.toml for errors".into();
                    }
                    a.mode = settings.background;
                    if let Some(name) = settings.theme {
                        if let Some(i) = a.themes.iter().position(|(n, _)| *n == name) {
                            a.index = i;
                            a.automatic = false;
                        } else {
                            a.warning = format!("Theme not found: {name}");
                        }
                    }
                }
                Ok(None) => {}
                Err(_) => a.warning = "Cannot read config.toml".into(),
            }
            a.path = Some(path);
        } else {
            a.warning = "Cannot find the settings folder".into();
        }
        a.apply();
        a
    }

    pub fn open(&self) -> bool {
        self.original.is_some()
    }

    pub fn begin(&mut self) {
        self.original = Some((self.index, self.mode, self.automatic));
    }

    fn apply(&mut self) {
        let bg = self.terminal.bg;
        if self.automatic {
            self.index = usize::from(bg.is_some_and(light));
        }
        let theme = self.themes[self.index].1;
        self.transparent = theme.transparent(self.mode, bg);
        self.active = theme.resolve(self.transparent, bg);
    }

    #[cfg(unix)]
    pub fn update_colors(&mut self, term: &TerminalColors) -> bool {
        let previous = (self.active, self.transparent);
        self.themes[crate::theme::TERMINAL].1 = Theme::terminal(term);
        if (self.terminal.bg, self.terminal.fg) != (term.bg, term.fg)
            && let Some(dir) = self.path.as_deref().and_then(Path::parent)
        {
            btop::refresh(&dir.join("themes"), term, &mut self.themes);
        }
        self.terminal = *term;
        self.apply();
        self.open() || previous != (self.active, self.transparent)
    }

    pub fn preview(&mut self, index: usize) {
        self.automatic = false;
        self.index = index.min(self.themes.len() - 1);
        self.apply();
    }

    pub fn step(&mut self, delta: isize) {
        self.preview(self.index.saturating_add_signed(delta));
    }

    pub fn cycle(&mut self) {
        self.mode = self.mode.next();
        self.apply();
    }

    pub fn cancel(&mut self) {
        if let Some((index, mode, automatic)) = self.original.take() {
            self.mode = mode;
            self.automatic = automatic;
            self.index = index;
            self.apply();
        }
    }

    pub fn keep(&mut self) -> io::Result<()> {
        self.original = None;
        self.automatic = false;
        if self.borrowed {
            return Ok(());
        }
        let path = self
            .path
            .as_deref()
            .ok_or_else(|| io::Error::other("no config directory"))?;
        if let Err(e) = save(path, &self.themes[self.index].0, self.mode) {
            self.warning = "Cannot save config.toml".into();
            return Err(e);
        }
        self.warning.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::hex;

    #[test]
    fn replaces_only_the_values_and_round_trips_escaped_names() {
        let input =
            "# header\r\ntheme  = 'red'  # mine\r\nother = 3\r\n[tools]\r\ntheme = 'dark'\r\n";
        let name = "my #1 \"blue\"\\.theme";
        let output = Settings::update(input.into(), name, Background::Off);
        assert_eq!(
            output,
            format!(
                "background = \"off\"\r\n{}",
                input.replace("'red'", &quoted(name))
            )
        );
        let s = Settings::parse(&output);
        assert!(!s.broken);
        assert_eq!(s.theme.as_deref(), Some(name));
        assert_eq!(s.background, Background::Off);
        let second = Settings::update(output.clone(), name, Background::Off);
        assert_eq!(second, output);
    }

    #[test]
    fn bad_setting_does_not_discard_the_other() {
        for bad in ["???", "1", "'abc", "", "false", "\"wrong\""] {
            let input = format!("background = {bad}\ntheme = \"green\" # keep\n");
            let s = Settings::parse(&input);
            assert!(s.broken, "{bad}");
            assert_eq!(s.theme.as_deref(), Some("green"), "{bad}");
            assert_eq!(s.background, Background::Auto);
            let updated = Settings::update(input, "nord", Background::On);
            let s = Settings::parse(&updated);
            assert_eq!(s.theme.as_deref(), Some("nord"), "{updated}");
            assert_eq!(s.background, Background::On, "{updated}");
            assert!(updated.contains("# keep"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn late_background_updates_imports_without_rereading_the_choice() {
        let dir = env::temp_dir().join(format!("mintop-import-{}", std::process::id()));
        fs::create_dir_all(dir.join("themes")).unwrap();
        let config = dir.join("config.toml");
        fs::write(dir.join("themes/ocean.theme"), "theme[main_bg]=\"\"").unwrap();
        fs::write(&config, "theme = 'ocean.theme'\n").unwrap();
        let mut a = Appearance::from_dir(&TerminalColors::default(), Some(dir.clone()));
        assert!(!a.transparent);
        fs::write(&config, "theme = 'red'\n").unwrap();
        let term = TerminalColors {
            bg: Some(hex("#fbfbfb")),
            ..Default::default()
        };
        assert!(a.update_colors(&term));
        assert!(!a.transparent);
        assert_eq!(a.themes[a.index].0, "ocean.theme");
        assert_eq!(Some(a.themes[a.index].1.background), term.bg);
        assert_ne!(Some(a.active.background), term.bg);
        a.cycle();
        assert!(a.transparent);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn config_and_themes_discovered_without_writing() {
        let dir = env::temp_dir().join(format!("mintop-load-{}", std::process::id()));
        let config = dir.join("config.toml");
        let term = TerminalColors {
            bg: Some(hex("#fcfcfc")),
            ..Default::default()
        };
        let load = || Appearance::from_dir(&term, Some(dir.clone()));
        let a = load();
        assert!(a.warning.is_empty() && !a.transparent && !dir.exists());
        assert_eq!(a.themes[a.index].0, "mint light");
        fs::create_dir_all(dir.join("themes")).unwrap();
        fs::write(dir.join("themes/my blue.theme"), "theme[main_bg]=\"#12\"").unwrap();
        fs::write(dir.join("themes/test.txt"), "").unwrap();
        fs::write(&config, "theme = 'my blue.theme'\nbackground = 'auto'").unwrap();
        let a = load();
        assert_eq!(a.themes.len(), 20);
        assert_eq!(a.themes[a.index].0, "my blue.theme");
        assert!(!a.transparent);
        assert!(a.warning.is_empty());
        fs::write(&config, "theme = 'mint'\nbackground = broken").unwrap();
        let a = load();
        assert_eq!(a.index, 0);
        assert!(!a.warning.is_empty() && !a.transparent);
        fs::write(&config, [255]).unwrap();
        let mut a = load();
        assert!(!a.transparent && a.warning.contains("Cannot read"));
        assert!(a.keep().is_err());
        assert_eq!(fs::read(&config).unwrap(), [255]);
        fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(all(test, unix))]
#[test]
fn elevated_settings_are_borrowed_only_when_needed() {
    let root = std::env::temp_dir().join(format!("mintop-root-{}", std::process::id()));
    let user = root.join("caller");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&user).unwrap();
    let user_file = user.join("config.toml");
    let data = "theme = 'dracula'\nbackground = 'off'\n";
    std::fs::write(&user_file, data).unwrap();
    let load =
        || Appearance::elevated(&TerminalColors::default(), root.clone(), Some(user.clone()));
    let mut a = load();
    assert_eq!(a.themes[a.index].0, "dracula");
    a.begin();
    a.preview(0);
    a.keep().unwrap();
    assert_eq!(std::fs::read_to_string(user_file).unwrap(), data);
    std::fs::write(root.join("config.toml"), "theme = 'nord'").unwrap();
    let a = load();
    assert_eq!(a.themes[a.index].0, "nord");
    std::fs::remove_dir_all(root).unwrap();
}
