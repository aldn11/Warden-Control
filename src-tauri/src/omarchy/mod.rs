use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use tauri::Emitter;

pub const OMARCHY_THEME_CHANGED_EVENT: &str = "omarchy-theme-changed";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiPalette {
    pub bg: String,
    pub bg_elevated: String,
    pub bg_surface: String,
    pub border: String,
    pub fg: String,
    pub fg_muted: String,
    pub accent: String,
    pub accent_fg: String,
    pub success: String,
    pub warning: String,
    pub error: String,
    pub info: String,
    pub selection: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnsiPalette {
    pub black: String,
    pub red: String,
    pub green: String,
    pub yellow: String,
    pub blue: String,
    pub magenta: String,
    pub cyan: String,
    pub white: String,
    pub bright_black: String,
    pub bright_red: String,
    pub bright_green: String,
    pub bright_yellow: String,
    pub bright_blue: String,
    pub bright_magenta: String,
    pub bright_cyan: String,
    pub bright_white: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeDefinition {
    pub id: String,
    pub name: String,
    pub source: String,
    pub ui: UiPalette,
    pub ansi: AnsiPalette,
}

pub fn tokyo_night_theme() -> ThemeDefinition {
    ThemeDefinition {
        id: "tokyo-night".to_string(),
        name: "Tokyo Night".to_string(),
        source: "builtin".to_string(),
        ui: UiPalette {
            bg: "#1a1b26".to_string(),
            bg_elevated: "#16161e".to_string(),
            bg_surface: "#24283b".to_string(),
            border: "#2f3549".to_string(),
            fg: "#c0caf5".to_string(),
            fg_muted: "#787c99".to_string(),
            accent: "#7aa2f7".to_string(),
            accent_fg: "#15161e".to_string(),
            success: "#9ece6a".to_string(),
            warning: "#e0af68".to_string(),
            error: "#f7768e".to_string(),
            info: "#7dcfff".to_string(),
            selection: "#33467c".to_string(),
        },
        ansi: AnsiPalette {
            black: "#15161e".to_string(),
            red: "#f7768e".to_string(),
            green: "#9ece6a".to_string(),
            yellow: "#e0af68".to_string(),
            blue: "#7aa2f7".to_string(),
            magenta: "#bb9af7".to_string(),
            cyan: "#7dcfff".to_string(),
            white: "#a9b1d6".to_string(),
            bright_black: "#414868".to_string(),
            bright_red: "#f7768e".to_string(),
            bright_green: "#9ece6a".to_string(),
            bright_yellow: "#e0af68".to_string(),
            bright_blue: "#7aa2f7".to_string(),
            bright_magenta: "#bb9af7".to_string(),
            bright_cyan: "#7dcfff".to_string(),
            bright_white: "#c0caf5".to_string(),
        },
    }
}

pub fn builtin_themes() -> Vec<ThemeDefinition> {
    vec![
        tokyo_night_theme(),
        ThemeDefinition {
            id: "catppuccin-mocha".to_string(),
            name: "Catppuccin Mocha".to_string(),
            source: "builtin".to_string(),
            ui: UiPalette {
                bg: "#1e1e2e".to_string(),
                bg_elevated: "#181825".to_string(),
                bg_surface: "#313244".to_string(),
                border: "#45475a".to_string(),
                fg: "#cdd6f4".to_string(),
                fg_muted: "#a6adc8".to_string(),
                accent: "#89b4fa".to_string(),
                accent_fg: "#11111b".to_string(),
                success: "#a6e3a1".to_string(),
                warning: "#f9e2af".to_string(),
                error: "#f38ba8".to_string(),
                info: "#89dceb".to_string(),
                selection: "#45475a".to_string(),
            },
            ansi: AnsiPalette {
                black: "#45475a".to_string(),
                red: "#f38ba8".to_string(),
                green: "#a6e3a1".to_string(),
                yellow: "#f9e2af".to_string(),
                blue: "#89b4fa".to_string(),
                magenta: "#f5c2e7".to_string(),
                cyan: "#94e2d5".to_string(),
                white: "#bac2de".to_string(),
                bright_black: "#585b70".to_string(),
                bright_red: "#f38ba8".to_string(),
                bright_green: "#a6e3a1".to_string(),
                bright_yellow: "#f9e2af".to_string(),
                bright_blue: "#89b4fa".to_string(),
                bright_magenta: "#f5c2e7".to_string(),
                bright_cyan: "#94e2d5".to_string(),
                bright_white: "#a6adc8".to_string(),
            },
        },
        ThemeDefinition {
            id: "gruvbox-dark".to_string(),
            name: "Gruvbox Dark".to_string(),
            source: "builtin".to_string(),
            ui: UiPalette {
                bg: "#282828".to_string(),
                bg_elevated: "#1d2021".to_string(),
                bg_surface: "#3c3836".to_string(),
                border: "#504945".to_string(),
                fg: "#ebdbb2".to_string(),
                fg_muted: "#a89984".to_string(),
                accent: "#83a598".to_string(),
                accent_fg: "#1d2021".to_string(),
                success: "#b8bb26".to_string(),
                warning: "#fabd2f".to_string(),
                error: "#fb4934".to_string(),
                info: "#8ec07c".to_string(),
                selection: "#504945".to_string(),
            },
            ansi: AnsiPalette {
                black: "#282828".to_string(),
                red: "#cc241d".to_string(),
                green: "#98971a".to_string(),
                yellow: "#d79921".to_string(),
                blue: "#458588".to_string(),
                magenta: "#b16286".to_string(),
                cyan: "#689d6a".to_string(),
                white: "#a89984".to_string(),
                bright_black: "#928374".to_string(),
                bright_red: "#fb4934".to_string(),
                bright_green: "#b8bb26".to_string(),
                bright_yellow: "#fabd2f".to_string(),
                bright_blue: "#83a598".to_string(),
                bright_magenta: "#d3869b".to_string(),
                bright_cyan: "#8ec07c".to_string(),
                bright_white: "#ebdbb2".to_string(),
            },
        },
        ThemeDefinition {
            id: "nord".to_string(),
            name: "Nord".to_string(),
            source: "builtin".to_string(),
            ui: UiPalette {
                bg: "#2e3440".to_string(),
                bg_elevated: "#242933".to_string(),
                bg_surface: "#3b4252".to_string(),
                border: "#4c566a".to_string(),
                fg: "#eceff4".to_string(),
                fg_muted: "#9aa5b8".to_string(),
                accent: "#88c0d0".to_string(),
                accent_fg: "#2e3440".to_string(),
                success: "#a3be8c".to_string(),
                warning: "#ebcb8b".to_string(),
                error: "#bf616a".to_string(),
                info: "#81a1c1".to_string(),
                selection: "#434c5e".to_string(),
            },
            ansi: AnsiPalette {
                black: "#3b4252".to_string(),
                red: "#bf616a".to_string(),
                green: "#a3be8c".to_string(),
                yellow: "#ebcb8b".to_string(),
                blue: "#81a1c1".to_string(),
                magenta: "#b48ead".to_string(),
                cyan: "#88c0d0".to_string(),
                white: "#e5e9f0".to_string(),
                bright_black: "#4c566a".to_string(),
                bright_red: "#bf616a".to_string(),
                bright_green: "#a3be8c".to_string(),
                bright_yellow: "#ebcb8b".to_string(),
                bright_blue: "#81a1c1".to_string(),
                bright_magenta: "#b48ead".to_string(),
                bright_cyan: "#8fbcbb".to_string(),
                bright_white: "#eceff4".to_string(),
            },
        },
        ThemeDefinition {
            id: "rose-pine".to_string(),
            name: "Rosé Pine".to_string(),
            source: "builtin".to_string(),
            ui: UiPalette {
                bg: "#191724".to_string(),
                bg_elevated: "#1f1d2e".to_string(),
                bg_surface: "#26233a".to_string(),
                border: "#403d52".to_string(),
                fg: "#e0def4".to_string(),
                fg_muted: "#908caa".to_string(),
                accent: "#c4a7e7".to_string(),
                accent_fg: "#191724".to_string(),
                success: "#9ccfd8".to_string(),
                warning: "#f6c177".to_string(),
                error: "#eb6f92".to_string(),
                info: "#31748f".to_string(),
                selection: "#403d52".to_string(),
            },
            ansi: AnsiPalette {
                black: "#26233a".to_string(),
                red: "#eb6f92".to_string(),
                green: "#31748f".to_string(),
                yellow: "#f6c177".to_string(),
                blue: "#9ccfd8".to_string(),
                magenta: "#c4a7e7".to_string(),
                cyan: "#ebbcba".to_string(),
                white: "#e0def4".to_string(),
                bright_black: "#6e6a86".to_string(),
                bright_red: "#eb6f92".to_string(),
                bright_green: "#31748f".to_string(),
                bright_yellow: "#f6c177".to_string(),
                bright_blue: "#9ccfd8".to_string(),
                bright_magenta: "#c4a7e7".to_string(),
                bright_cyan: "#ebbcba".to_string(),
                bright_white: "#e0def4".to_string(),
            },
        },
    ]
}

pub fn default_omarchy_theme_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|cfg| cfg.join("omarchy").join("current").join("theme"))
}

pub fn is_valid_hex_color(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.len() != 7 || !trimmed.starts_with('#') {
        return false;
    }
    trimmed[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn normalize_hex(value: &str) -> Option<String> {
    let trimmed = value.trim().trim_matches('"').trim_matches('\'');
    if let Some(hex) = trimmed.strip_prefix("0x") {
        let candidate = format!("#{hex}");
        return is_valid_hex_color(&candidate).then(|| candidate.to_lowercase());
    }
    is_valid_hex_color(trimmed).then(|| trimmed.to_lowercase())
}

fn parse_colors_toml(content: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(value) = toml::from_str::<toml::Value>(content) else {
        return map;
    };
    if let Some(table) = value.as_table() {
        for (key, val) in table {
            if let Some(s) = val.as_str() {
                if let Some(hex) = normalize_hex(s) {
                    map.insert(key.to_lowercase(), hex);
                }
            }
        }
    }
    map
}

fn parse_alacritty_toml(content: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(value) = toml::from_str::<toml::Value>(content) else {
        return map;
    };
    let Some(colors) = value.get("colors").and_then(toml::Value::as_table) else {
        return map;
    };

    if let Some(primary) = colors.get("primary").and_then(toml::Value::as_table) {
        if let Some(bg) = primary
            .get("background")
            .and_then(toml::Value::as_str)
            .and_then(normalize_hex)
        {
            map.insert("background".to_string(), bg);
        }
        if let Some(fg) = primary
            .get("foreground")
            .and_then(toml::Value::as_str)
            .and_then(normalize_hex)
        {
            map.insert("foreground".to_string(), fg);
        }
    }

    if let Some(normal) = colors.get("normal").and_then(toml::Value::as_table) {
        for (idx, name) in [
            "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
        ]
        .iter()
        .enumerate()
        {
            if let Some(hex) = normal
                .get(*name)
                .and_then(toml::Value::as_str)
                .and_then(normalize_hex)
            {
                map.insert(format!("color{idx}"), hex);
            }
        }
    }

    if let Some(bright) = colors.get("bright").and_then(toml::Value::as_table) {
        for (idx, name) in [
            "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
        ]
        .iter()
        .enumerate()
        {
            if let Some(hex) = bright
                .get(*name)
                .and_then(toml::Value::as_str)
                .and_then(normalize_hex)
            {
                map.insert(format!("color{}", idx + 8), hex);
            }
        }
    }

    map
}

fn parse_waybar_css(content: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("@define-color ") {
            let clean = rest.trim_end_matches(';').trim();
            let mut parts = clean.split_whitespace();
            if let (Some(name), Some(val)) = (parts.next(), parts.next()) {
                if let Some(hex) = normalize_hex(val) {
                    map.insert(name.to_lowercase(), hex);
                }
            }
        }
    }
    map
}

/// Carrega e mescla tokens de cor de um diretório de tema Omarchy.
/// Retorna `None` se o diretório não existir ou não contiver nenhum arquivo de tema válido.
pub fn load_omarchy_theme_from_dir(dir: &Path) -> Option<ThemeDefinition> {
    if !dir.exists() {
        return None;
    }

    let mut tokens: HashMap<String, String> = HashMap::new();

    if let Ok(waybar) = fs::read_to_string(dir.join("waybar.css")) {
        tokens.extend(parse_waybar_css(&waybar));
    }
    if let Ok(alacritty) = fs::read_to_string(dir.join("alacritty.toml")) {
        tokens.extend(parse_alacritty_toml(&alacritty));
    }
    if let Ok(colors) = fs::read_to_string(dir.join("colors.toml")) {
        tokens.extend(parse_colors_toml(&colors));
    }

    if tokens.is_empty() {
        return None;
    }

    let mut theme = tokyo_night_theme();
    theme.id = "omarchy".to_string();
    theme.name = "Omarchy Sync".to_string();
    theme.source = "omarchy".to_string();

    let pick = |keys: &[&str], fallback: &str| -> String {
        for key in keys {
            if let Some(val) = tokens.get(*key) {
                return val.clone();
            }
        }
        fallback.to_string()
    };

    theme.ui.bg = pick(&["background", "bg"], &theme.ui.bg);
    theme.ui.bg_elevated = pick(
        &["background_elevated", "color0", "background"],
        &theme.ui.bg_elevated,
    );
    theme.ui.bg_surface = pick(
        &["selection_background", "color8", "background"],
        &theme.ui.bg_surface,
    );
    theme.ui.border = pick(&["border", "color8"], &theme.ui.border);
    theme.ui.fg = pick(&["foreground", "fg"], &theme.ui.fg);
    theme.ui.fg_muted = pick(&["color7", "color8"], &theme.ui.fg_muted);
    theme.ui.accent = pick(&["accent", "color4", "color12"], &theme.ui.accent);
    theme.ui.accent_fg = pick(&["background", "color0"], &theme.ui.accent_fg);
    theme.ui.success = pick(&["color2", "color10"], &theme.ui.success);
    theme.ui.warning = pick(&["color3", "color11"], &theme.ui.warning);
    theme.ui.error = pick(&["color1", "color9"], &theme.ui.error);
    theme.ui.info = pick(&["color6", "color14"], &theme.ui.info);
    theme.ui.selection = pick(&["selection_background", "color8"], &theme.ui.selection);

    theme.ansi.black = pick(&["color0"], &theme.ansi.black);
    theme.ansi.red = pick(&["color1"], &theme.ansi.red);
    theme.ansi.green = pick(&["color2"], &theme.ansi.green);
    theme.ansi.yellow = pick(&["color3"], &theme.ansi.yellow);
    theme.ansi.blue = pick(&["color4"], &theme.ansi.blue);
    theme.ansi.magenta = pick(&["color5"], &theme.ansi.magenta);
    theme.ansi.cyan = pick(&["color6"], &theme.ansi.cyan);
    theme.ansi.white = pick(&["color7"], &theme.ansi.white);
    theme.ansi.bright_black = pick(&["color8"], &theme.ansi.bright_black);
    theme.ansi.bright_red = pick(&["color9", "color1"], &theme.ansi.bright_red);
    theme.ansi.bright_green = pick(&["color10", "color2"], &theme.ansi.bright_green);
    theme.ansi.bright_yellow = pick(&["color11", "color3"], &theme.ansi.bright_yellow);
    theme.ansi.bright_blue = pick(&["color12", "color4"], &theme.ansi.bright_blue);
    theme.ansi.bright_magenta = pick(&["color13", "color5"], &theme.ansi.bright_magenta);
    theme.ansi.bright_cyan = pick(&["color14", "color6"], &theme.ansi.bright_cyan);
    theme.ansi.bright_white = pick(&["color15", "color7"], &theme.ansi.bright_white);

    Some(theme)
}

pub fn load_current_omarchy_theme() -> Option<ThemeDefinition> {
    let dir = default_omarchy_theme_dir()?;
    load_omarchy_theme_from_dir(&dir)
}

/// Inicia o watcher de tema do Omarchy em background.
/// Retorna o watcher para manter vivo no estado gerenciado do Tauri; retorna `None` se
/// o diretório do Omarchy não existir (degradação limpa).
pub fn start_theme_watcher(app_handle: tauri::AppHandle) -> Option<RecommendedWatcher> {
    let theme_dir = default_omarchy_theme_dir()?;
    let watch_target = if theme_dir.exists() {
        theme_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| theme_dir.clone())
    } else {
        tracing::info!(
            "Diretório de tema Omarchy não encontrado ({}); fallback para temas embutidos.",
            theme_dir.display()
        );
        return None;
    };

    let theme_dir_for_cb = theme_dir.clone();
    let watcher_res = notify::recommended_watcher(move |res: notify::Result<Event>| {
        if res.is_ok() {
            if let Some(theme) = load_omarchy_theme_from_dir(&theme_dir_for_cb) {
                let _ = app_handle.emit(OMARCHY_THEME_CHANGED_EVENT, theme);
            }
        }
    });

    match watcher_res {
        Ok(mut watcher) => {
            if let Err(err) = watcher.watch(&watch_target, RecursiveMode::Recursive) {
                tracing::warn!(
                    "Falha ao monitorar diretório Omarchy ({}): {err}",
                    watch_target.display()
                );
                return None;
            }
            tracing::info!("Omarchy Theme Sync ativo em {}", watch_target.display());
            Some(watcher)
        }
        Err(err) => {
            tracing::warn!("Falha ao inicializar watcher de temas Omarchy: {err}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("warden-omarchy-test-{name}-{nanos}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn builtin_themes_have_five_entries_with_valid_hex() {
        let themes = builtin_themes();
        assert_eq!(themes.len(), 5);
        for theme in &themes {
            assert!(
                is_valid_hex_color(&theme.ui.bg),
                "invalid bg in {}",
                theme.id
            );
            assert!(
                is_valid_hex_color(&theme.ui.fg),
                "invalid fg in {}",
                theme.id
            );
            assert!(
                is_valid_hex_color(&theme.ui.accent),
                "invalid accent in {}",
                theme.id
            );
            assert!(
                is_valid_hex_color(&theme.ansi.red),
                "invalid ansi.red in {}",
                theme.id
            );
        }
    }

    #[test]
    fn parses_colors_toml_theme() {
        let dir = temp_dir("colors-toml");
        fs::write(
            dir.join("colors.toml"),
            r##"
background = "#10141c"
foreground = "#e6edf3"
accent = "#58a6ff"
color1 = "#ff7b72"
color2 = "#3fb950"
color4 = "#58a6ff"
"##,
        )
        .expect("write colors.toml");

        let theme = load_omarchy_theme_from_dir(&dir).expect("should load theme");
        assert_eq!(theme.id, "omarchy");
        assert_eq!(theme.ui.bg, "#10141c");
        assert_eq!(theme.ui.fg, "#e6edf3");
        assert_eq!(theme.ui.accent, "#58a6ff");
        assert_eq!(theme.ui.error, "#ff7b72");
        assert_eq!(theme.ui.success, "#3fb950");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_alacritty_toml_and_waybar_css_fallback() {
        let dir = temp_dir("alacritty-waybar");
        fs::write(
            dir.join("waybar.css"),
            "@define-color background #0b0e14;\n@define-color foreground #bfbdb6;\n@define-color accent #e6b450;\n",
        )
        .expect("write waybar.css");
        fs::write(
            dir.join("alacritty.toml"),
            r##"
[colors.primary]
background = "0x0b0e14"
foreground = "#bfbdb6"

[colors.normal]
red = "#f07178"
green = "#aad94c"
"##,
        )
        .expect("write alacritty.toml");

        let theme = load_omarchy_theme_from_dir(&dir).expect("should load theme");
        assert_eq!(theme.ui.bg, "#0b0e14");
        assert_eq!(theme.ui.accent, "#e6b450");
        assert_eq!(theme.ansi.red, "#f07178");
        assert_eq!(theme.ansi.green, "#aad94c");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn handles_partial_and_corrupted_theme_files_gracefully() {
        let dir = temp_dir("corrupted");
        fs::write(dir.join("colors.toml"), "not valid toml = [[[").expect("write invalid toml");
        fs::write(
            dir.join("waybar.css"),
            "@define-color background invalidcolor;\n@define-color foreground #abcdef;\n",
        )
        .expect("write partial waybar");

        let theme = load_omarchy_theme_from_dir(&dir).expect("should fallback with valid token");
        assert_eq!(theme.ui.fg, "#abcdef");
        // background fell back cleanly to Tokyo Night default
        assert_eq!(theme.ui.bg, tokyo_night_theme().ui.bg);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn returns_none_when_omarchy_dir_missing() {
        let missing = PathBuf::from("/tmp/warden-nonexistent-omarchy-dir-99999");
        assert!(load_omarchy_theme_from_dir(&missing).is_none());
    }
}
