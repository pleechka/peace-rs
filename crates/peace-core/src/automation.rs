//! Configurations that count besides the chosen one, and what chooses one by itself.
use crate::ini::Ini;

/// Sections of Peace's settings.
const ALWAYS: &str = "Automation Active Always";
const KEYS_ON: &str = "Automation Active Hotkeys On";
const KEYS_OFF: &str = "Automation Active Hotkeys Off";
const PROGRAMS: &str = "Automation Active Process";
const DEVICES: &str = "Automation Active Device";

/// A configuration that is chosen while a program runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Program {
    pub preset: String,
    /// The name of its file, like `player.exe`.
    pub program: String,
}

/// A configuration that is chosen together with a device.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Device {
    pub preset: String,
    pub name: String,
    pub guid: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Automation {
    /// These are active all the time.
    pub always: Vec<String>,
    /// These are switched on and off by their hotkey or in the tray menu.
    pub keys: Vec<(String, bool)>,
    pub programs: Vec<Program>,
    pub devices: Vec<Device>,
}

impl Automation {
    pub fn read(ini: &Ini) -> Self {
        let values = |section: &str| ini.section(section).map(|(_, v)| v.to_string()).filter(|v| !v.is_empty()).collect::<Vec<_>>();
        let keys = |section, on| values(section).into_iter().map(move |name| (name, on));
        Automation {
            always: values(ALWAYS),
            keys: keys(KEYS_ON, true).chain(keys(KEYS_OFF, false)).collect(),
            programs: values(PROGRAMS).iter().filter_map(|v| v.split_once('|')).map(|(preset, program)| Program { preset: preset.into(), program: program.into() }).collect(),
            // Before 1.5.1 Peace only stored the name of the device.
            devices: values(DEVICES).iter().filter_map(|v| v.split_once('|')).map(|(preset, rest)| {
                let (name, guid) = rest.split_once('|').unwrap_or((rest, ""));
                Device { preset: preset.into(), name: name.into(), guid: guid.into() }
            }).collect(),
        }
    }

    /// The sections with their lines, as Peace numbers them.
    pub fn sections(&self) -> [(&'static str, Vec<(String, String)>); 5] {
        let lines = |all: &mut dyn Iterator<Item = (usize, String)>| all.map(|(i, v)| (i.to_string(), v)).collect();
        let keys = |on| lines(&mut self.keys.iter().enumerate().filter(|k| k.1.1 == on).map(|(i, k)| (i, k.0.clone())));
        [
            (ALWAYS, lines(&mut self.always.iter().cloned().enumerate())),
            (KEYS_ON, keys(true)),
            (KEYS_OFF, keys(false)),
            (PROGRAMS, lines(&mut self.programs.iter().map(|p| format!("{}|{}", p.preset, p.program)).enumerate())),
            (DEVICES, lines(&mut self.devices.iter().map(|d| format!("{}|{}|{}", d.preset, d.name, d.guid)).enumerate())),
        ]
    }

    pub fn is_empty(&self) -> bool { *self == Automation::default() }

    /// Drops everything about configurations that are not there.
    pub fn retain(&mut self, there: impl Fn(&str) -> bool) {
        self.always.retain(|p| there(p));
        self.keys.retain(|k| there(&k.0));
        self.programs.retain(|p| there(&p.preset));
        self.devices.retain(|d| there(&d.preset));
    }

    pub fn rename(&mut self, from: &str, to: &str) {
        let names = self.always.iter_mut().chain(self.keys.iter_mut().map(|k| &mut k.0)).chain(self.programs.iter_mut().map(|p| &mut p.preset)).chain(self.devices.iter_mut().map(|d| &mut d.preset));
        for name in names.filter(|n| *n == from) { *name = to.into(); }
    }

    /// Whether a configuration is switched by its hotkey, and if it is on.
    pub fn key(&mut self, preset: &str) -> Option<&mut bool> { self.keys.iter_mut().find(|k| k.0 == preset).map(|k| &mut k.1) }
}

/// Configurations that become active together, stored in a file of their own.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Set {
    pub key: String,
    /// The number other programs know it by.
    pub id: String,
    /// The configuration that is chosen in the window.
    pub main: String,
    pub presets: Vec<String>,
}

impl Set {
    pub fn read(ini: &Ini) -> Self {
        let general = |key| ini.string("General", key);
        Set { key: general("HotKey"), id: general("Id"), main: general("Configuration"), presets: (1..).map_while(|i| ini.get("Configurations", &i.to_string())).take_while(|p| !p.is_empty()).map(str::to_string).collect() }
    }

    pub fn text(&self) -> String {
        let mut ini = Ini::default();
        for (key, value) in [("HotKey", &self.key), ("Id", &self.id), ("Configuration", &self.main)] {
            if !value.is_empty() { ini.set("General", key, value); }
        }
        for (i, preset) in self.presets.iter().enumerate() { ini.set("Configurations", &(i + 1).to_string(), preset); }
        ini.text()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS: &str = "[General]\r\nAutomation=1\r\n[Automation Active Always]\r\n0=Rock\r\n1=Bass\r\n[Automation Active Hotkeys On]\r\n1=Night\r\n[Automation Active Hotkeys Off]\r\n0=Voice\r\n\
        [Automation Active Process]\r\n0=Rock|player.exe\r\n[Automation Active Device]\r\n0=Bass|Speakers, Sound card|{1}\r\n1=Rock|Old device\r\n";

    #[test]
    fn is_read_and_written_like_in_peace() {
        let mut a = Automation::read(&Ini::parse(SETTINGS));
        assert_eq!(a.always, ["Rock", "Bass"]);
        assert_eq!(a.keys, [("Night".to_string(), true), ("Voice".to_string(), false)]);
        assert_eq!(a.programs, [Program { preset: "Rock".into(), program: "player.exe".into() }]);
        assert_eq!((a.devices[0].guid.as_str(), a.devices[1].name.as_str(), a.devices[1].guid.as_str()), ("{1}", "Old device", ""));
        let mut ini = Ini::default();
        for (section, lines) in a.sections() { for (k, v) in lines { ini.set(section, &k, &v); } }
        assert_eq!(Automation::read(&ini), a);
        *a.key("Voice").unwrap() = true;
        assert!(a.key("Rock").is_none() && a.sections()[2].1.is_empty());
    }

    #[test]
    fn follows_the_configurations() {
        let mut a = Automation::read(&Ini::parse(SETTINGS));
        a.rename("Rock", "Metal");
        assert_eq!((a.always[0].as_str(), a.programs[0].preset.as_str(), a.devices[1].preset.as_str()), ("Metal", "Metal", "Metal"));
        a.retain(|p| p == "Night");
        assert_eq!(a, Automation { keys: vec![("Night".into(), true)], ..Default::default() });
        a.retain(|_| false);
        assert!(a.is_empty());
    }

    #[test]
    fn a_set_keeps_everything() {
        let set = Set { key: "F5".into(), id: "7".into(), main: "Rock".into(), presets: vec!["Bass".into(), "Night".into()] };
        assert_eq!(Set::read(&Ini::parse(&set.text())), set);
        assert_eq!(Set::read(&Ini::parse(&Set::default().text())), Set::default());
        assert_eq!(set.text(), "[General]\r\nHotKey=F5\r\nId=7\r\nConfiguration=Rock\r\n[Configurations]\r\n1=Bass\r\n2=Night\r\n");
    }
}
