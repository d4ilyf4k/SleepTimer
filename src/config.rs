use crate::i18n::Lang;
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub lang: Lang,
    pub close_behavior: String, // "ASK" | "TRAY" | "QUIT"
    pub custom_minutes: u32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            lang: Lang::detect_os(),
            close_behavior: "ASK".to_string(),
            custom_minutes: 45,
        }
    }
}

fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("SleepTimer").join("config.ini"))
}

impl AppConfig {
    pub fn load() -> Self {
        let mut cfg = Self::default();
        let Some(path) = config_path() else {
            return cfg;
        };
        let Ok(content) = fs::read_to_string(path) else {
            return cfg;
        };

        for line in content.lines() {
            if let Some((key, val)) = line.split_once('=') {
                let k = key.trim();
                let v = val.trim();
                match k {
                    "lang" => cfg.lang = Lang::from_code(v),
                    "close_behavior" => {
                        if matches!(v, "ASK" | "TRAY" | "QUIT") {
                            cfg.close_behavior = v.to_string();
                        }
                    }
                    "custom_minutes" => {
                        if let Ok(mins) = v.parse::<u32>() {
                            cfg.custom_minutes = mins.clamp(1, 240);
                        }
                    }
                    _ => {}
                }
            }
        }
        cfg
    }

    pub fn save(&self) {
        let Some(path) = config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let content = format!(
            "lang={}\nclose_behavior={}\ncustom_minutes={}\n",
            self.lang.code(),
            self.close_behavior,
            self.custom_minutes
        );
        let _ = fs::write(path, content);
    }
}
