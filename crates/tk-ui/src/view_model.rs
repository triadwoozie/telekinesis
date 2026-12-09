//! Pure, testable UI state and view-model logic for Telekinesis.
use std::collections::HashSet;
use std::path::PathBuf;
use tk_core::classifier::{ClassifiedTorrentFile, evaluate_ram_cap};
use tk_core::{Fsr4Mode, GameEntry, InstallJob, RamCapMode, Settings};
use tk_torrent::ResolvedTorrent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavRoute {
    Library,
    Downloads,
    RunnersAndPrefixes,
    Settings,
}

#[derive(Debug, Clone)]
pub struct NavHistory {
    stack: Vec<NavRoute>,
    cursor: usize,
}

impl Default for NavHistory {
    fn default() -> Self {
        Self {
            stack: vec![NavRoute::Library],
            cursor: 0,
        }
    }
}

#[allow(dead_code)]
impl NavHistory {
    pub fn current(&self) -> NavRoute {
        self.stack[self.cursor]
    }

    pub fn push(&mut self, route: NavRoute) {
        if self.current() == route {
            return;
        }
        self.stack.truncate(self.cursor + 1);
        self.stack.push(route);
        self.cursor = self.stack.len() - 1;
    }

    pub fn can_back(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_forward(&self) -> bool {
        self.cursor + 1 < self.stack.len()
    }

    pub fn back(&mut self) -> NavRoute {
        if self.can_back() {
            self.cursor -= 1;
        }
        self.current()
    }

    pub fn forward(&mut self) -> NavRoute {
        if self.can_forward() {
            self.cursor += 1;
        }
        self.current()
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryCategory {
    AllGames,
    Installed,
    Installing,
    Favorites,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    RecentlyPlayed,
    Alphabetical,
    InstallSize,
    DateAdded,
}

impl SortBy {
    pub fn label(self) -> &'static str {
        match self {
            Self::RecentlyPlayed => "Recently Played",
            Self::Alphabetical => "Alphabetical",
            Self::InstallSize => "Install Size",
            Self::DateAdded => "Date Added",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct LibraryFilter {
    pub fsr4_only: bool,
    pub has_prefix_overrides: bool,
    pub installing_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    Inspector,
    Achievements,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageCategory {
    InstalledGames,
    RepackStaging,
    ProtonRunners,
    WinePrefixes,
    BuildSnapshots,
    ArtMetadata,
}

#[allow(dead_code)]
impl StorageCategory {
    pub const ALL: [Self; 6] = [
        Self::InstalledGames,
        Self::RepackStaging,
        Self::ProtonRunners,
        Self::WinePrefixes,
        Self::BuildSnapshots,
        Self::ArtMetadata,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::InstalledGames => "Installed Games",
            Self::RepackStaging => "Repack Staging",
            Self::ProtonRunners => "Proton Runners",
            Self::WinePrefixes => "Wine Prefixes",
            Self::BuildSnapshots => "Build Snapshots",
            Self::ArtMetadata => "Art & Metadata",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::InstalledGames => {
                "Unpacked Windows game directories registered in your Telekinesis library. Removing a game deletes its files from disk."
            }
            Self::RepackStaging => {
                "Temporary .bin archives and setup.exe files from repacks. Safe to remove once installation has completed."
            }
            Self::ProtonRunners => {
                "Pinned GE-Proton10-26 installer runtime and Proton-CachyOS gameplay builds. Keep at least one active runner."
            }
            Self::WinePrefixes => {
                "Per-game Wine/Proton prefixes cloned from _base_template using zero-overhead CoW reflinks or fuse-overlayfs."
            }
            Self::BuildSnapshots => {
                "Copy-on-Write build snapshots captured before updates or mods so you can roll back instantaneously."
            }
            Self::ArtMetadata => {
                "Cached 600x900 Steam vertical covers and hero banners. Safe to remove; artwork re-fetches automatically."
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AddModalTab {
    #[default]
    Repack,
    SteamGame,
    LocalGame,
}

#[derive(Debug, Clone)]
pub struct PreFlightState {
    pub active_tab: AddModalTab,
    pub source_input: String,
    pub local_game_input: String,
    pub local_exe_input: String,
    pub local_appid_input: String,
    pub local_launch_args: String,
    pub local_title_input: String,
    pub steam_games: Option<Vec<tk_core::steam_import::InstalledSteamGame>>,
    pub steam_games_loading: bool,
    pub steam_appid_input: String,
    pub steam_title: String,
    pub steam_install_dir: PathBuf,
    pub steam_exe_input: String,
    pub steam_launch_args: String,
    pub steam_art_preview: Option<tk_core::steam::SteamArt>,
    pub steam_resolving: bool,
    pub resolving: bool,
    pub error: Option<String>,
    pub resolved: Option<ResolvedTorrent>,
    pub files: Vec<ClassifiedTorrentFile>,
    pub use_temp_staging: bool,
    pub staging_dir: PathBuf,
    pub install_dir: PathBuf,
    pub add_defender_exclusions: bool,
    pub ram_cap_mode: RamCapMode,
    #[allow(dead_code)]
    pub filter_files_open: bool,
    pub unverified_acknowledged: bool,
}

impl PreFlightState {
    pub fn new(settings: &Settings, total_ram_bytes: u64, avail_ram_bytes: u64) -> Self {
        let decision = evaluate_ram_cap(settings.ram_cap_mode, total_ram_bytes, avail_ram_bytes);
        Self {
            active_tab: AddModalTab::Repack,
            source_input: String::new(),
            local_game_input: String::new(),
            local_exe_input: String::new(),
            local_appid_input: String::new(),
            local_launch_args: String::new(),
            local_title_input: String::new(),
            steam_games: None,
            steam_games_loading: false,
            steam_appid_input: String::new(),
            steam_title: String::new(),
            steam_install_dir: PathBuf::new(),
            steam_exe_input: String::new(),
            steam_launch_args: String::new(),
            steam_art_preview: None,
            steam_resolving: false,
            resolving: false,
            error: None,
            resolved: None,
            files: Vec::new(),
            use_temp_staging: true,
            staging_dir: settings.default_staging_dir.clone(),
            install_dir: settings.default_install_dir.clone(),
            add_defender_exclusions: cfg!(target_os = "windows"),
            ram_cap_mode: decision.mode,
            filter_files_open: false,
            unverified_acknowledged: false,
        }
    }
}

pub fn filter_and_sort_games<'a>(
    games: &'a [GameEntry],
    category: LibraryCategory,
    search: &str,
    sort_by: SortBy,
    filter: &LibraryFilter,
    favorites: &HashSet<String>,
    games_with_overrides: &HashSet<String>,
) -> Vec<&'a GameEntry> {
    if category == LibraryCategory::Installing || filter.installing_only {
        return Vec::new();
    }

    let q = search.trim().to_ascii_lowercase();
    let mut out: Vec<&GameEntry> = games
        .iter()
        .filter(|g| {
            if !q.is_empty() && !g.title.to_ascii_lowercase().contains(&q) {
                return false;
            }
            if category == LibraryCategory::Favorites && !favorites.contains(&g.game_id) {
                return false;
            }
            if filter.fsr4_only && g.fsr4_mode == Fsr4Mode::Off {
                return false;
            }
            if filter.has_prefix_overrides && !games_with_overrides.contains(&g.game_id) {
                return false;
            }
            true
        })
        .collect();

    out.sort_by(|a, b| {
        a.is_uninstalled
            .cmp(&b.is_uninstalled)
            .then_with(|| match sort_by {
                SortBy::Alphabetical => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
                SortBy::RecentlyPlayed => b.last_played_at.cmp(&a.last_played_at),
                SortBy::InstallSize | SortBy::DateAdded => b.game_id.cmp(&a.game_id),
            })
    });
    out
}

#[allow(dead_code)]
pub fn recent_games(games: &[GameEntry], limit: usize) -> Vec<&GameEntry> {
    let mut sorted: Vec<&GameEntry> = games.iter().collect();
    sorted.sort_by_key(|a| std::cmp::Reverse(a.last_played_at));
    sorted.truncate(limit);
    sorted
}

pub fn active_jobs(jobs: &[InstallJob]) -> Vec<&InstallJob> {
    jobs.iter().filter(|j| !j.stage.is_terminal()).collect()
}

pub fn dock_or_failed_jobs(jobs: &[InstallJob]) -> Vec<&InstallJob> {
    jobs.iter()
        .filter(|j| !j.stage.is_terminal() || j.stage == tk_core::InstallStage::Failed)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_game(id: &str, title: &str, fsr4: Fsr4Mode, last_played: Option<i64>) -> GameEntry {
        GameEntry {
            game_id: id.to_string(),
            title: title.to_string(),
            exe_path: PathBuf::from("/games/game.exe"),
            install_dir: PathBuf::from("/games"),
            prefix_path: PathBuf::from("/prefixes"),
            steam_app_id: None,
            cover_path: None,
            hero_path: None,
            banner_path: None,
            runner_id: "Proton-CachyOS".to_string(),
            fsr4_mode: fsr4,
            fsr4_indicator: false,
            mlfg_upgrade: false,
            gamescope_enabled: false,
            gamescope_args: String::new(),
            mangohud_enabled: false,
            mangohud_config: String::new(),
            playtime_seconds: 0,
            last_played_at: last_played,
            file_version: None,
            is_running: false,
            platform: tk_core::GamePlatform::WindowsProton,
            launch_args: String::new(),
            env_vars: Vec::new(),
            gamemode_enabled: false,
            ld_preload: None,
            ld_library_path: None,
            lutris_slug: None,
            linuwux_config: Default::default(),
            install_origin: tk_core::InstallOrigin::Managed,
            created_prefix_path: None,
            created_shortcut_path: None,
            staging_path: None,
            working_dir: None,
            is_uninstalled: false,
            source_uri: None,
            cached_torrent_path: None,
            selected_packs: Vec::new(),
        }
    }

    #[test]
    fn nav_history_back_forward_round_trip() {
        let mut hist = NavHistory::default();
        assert_eq!(hist.current(), NavRoute::Library);
        assert!(!hist.can_back());
        hist.push(NavRoute::Downloads);
        hist.push(NavRoute::Settings);
        assert!(hist.can_back());
        assert_eq!(hist.back(), NavRoute::Downloads);
        assert!(hist.can_forward());
        assert_eq!(hist.forward(), NavRoute::Settings);
    }

    #[test]
    fn library_filter_and_sort_works() {
        let games = vec![
            sample_game("g1", "Zelda", Fsr4Mode::Off, Some(10)),
            sample_game("g2", "Alan Wake", Fsr4Mode::Rdna4, Some(50)),
            sample_game("g3", "Cyberpunk", Fsr4Mode::Rdna3, Some(30)),
        ];
        let favs = HashSet::from(["g2".to_string()]);
        let overrides = HashSet::from(["g3".to_string()]);

        let alpha = filter_and_sort_games(
            &games,
            LibraryCategory::AllGames,
            "",
            SortBy::Alphabetical,
            &LibraryFilter::default(),
            &favs,
            &overrides,
        );
        assert_eq!(
            alpha.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(),
            vec!["Alan Wake", "Cyberpunk", "Zelda"]
        );

        let fsr_only = filter_and_sort_games(
            &games,
            LibraryCategory::AllGames,
            "",
            SortBy::RecentlyPlayed,
            &LibraryFilter {
                fsr4_only: true,
                ..Default::default()
            },
            &favs,
            &overrides,
        );
        assert_eq!(fsr_only.len(), 2);
        assert_eq!(fsr_only[0].game_id, "g2");

        let fav_list = filter_and_sort_games(
            &games,
            LibraryCategory::Favorites,
            "",
            SortBy::Alphabetical,
            &LibraryFilter::default(),
            &favs,
            &overrides,
        );
        assert_eq!(fav_list.len(), 1);
        assert_eq!(fav_list[0].game_id, "g2");
    }

    #[test]
    fn preflight_state_initializes_from_settings_and_ram() {
        let settings = Settings::with_defaults(PathBuf::from("/games"), PathBuf::from("/staging"));
        let gib = 1024 * 1024 * 1024;
        let state = PreFlightState::new(&settings, 16 * gib, 8 * gib);
        assert!(state.use_temp_staging);
        assert!(!state.filter_files_open);
        assert_eq!(state.ram_cap_mode, RamCapMode::Auto);
    }

    #[test]
    fn uninstalled_games_always_sort_after_installed() {
        let mut g_uninst = sample_game("g1", "Alpha Uninstalled", Fsr4Mode::Off, Some(999));
        g_uninst.is_uninstalled = true;
        let g_inst = sample_game("g2", "Zelda Installed", Fsr4Mode::Off, Some(10));
        let games = vec![g_uninst, g_inst];

        let sorted = filter_and_sort_games(
            &games,
            LibraryCategory::AllGames,
            "",
            SortBy::Alphabetical,
            &LibraryFilter::default(),
            &HashSet::new(),
            &HashSet::new(),
        );
        assert_eq!(sorted.len(), 2);
        assert_eq!(sorted[0].game_id, "g2");
        assert_eq!(sorted[1].game_id, "g1");
    }
}
