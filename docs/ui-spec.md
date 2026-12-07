# Telekinesis UI Specification

Telekinesis's desktop interface (`crates/tk-ui`) synthesizes structural and visual patterns from three references:
1. **LongshotLauncher (`9b3d202b`)**: Launcher layout hierarchy, card density, tabular numeric readouts, and onboarding empty-state ergonomics.
2. **Astryx**: Surface layering, spacing rhythm, minimal chrome, disclosure rows, and disciplined control states translated into pure-Rust `eframe`/`egui`.
3. **Epic Games Launcher**: Spatial shell (top chrome, sub-header category tabs + centered pill search + view/sort controls, 6-column vertical cover grid, dockable right contextual Inspector/Activity panel, persistent bottom status bar, and 2-column Downloads telemetry + storage sidebar).

## 1. Module Structure (`crates/tk-ui/src/`)

- `theme.rs`: Visual tokens (`#121214` deep canvas, `#18181a` surface, `#1f1f24` elevated panels/inspector/modals, `#2a2a30` interactive controls, `#34343c` hover & 1px borders, `#1269cc` primary action, `#6d9ac7` secondary, `#51eefc` telemetry/focus, `#ffffff`/`#b4b4bc`/`#7c7c86` text hierarchy).
- `icons.rs`: Dedicated `egui::Painter` symbolic/Adwaita vector paths (`1.5px` stroke). Zero emojis.
- `widgets.rs`: Reusable Astryx + Longshot controls (`primary_button`, `secondary_button`, `icon_button`, `sub_tab`, `pill_search_bar`, `checkbox`, `toggle_switch`, `disclosure_row`, `progress_bar`, `dual_area_sparkline`, `badge_pill`).
- `view_model.rs`: Pure, unit-tested UI state and filtering/sorting logic (`NavHistory`, `LibraryCategory`, `ViewMode`, `SortBy`, `LibraryFilter`, `PreFlightState`, `filter_and_sort_games`, `recent_games`).
- `backend.rs`: Dedicated Tokio runtime communicating with `egui` via bounded `mpsc` channels and `egui::Context::request_repaint()`.
- `app.rs`: Main `eframe::App` shell, views, modals, and dockable inspector.

## 2. Application Shell

- **Top Navigation Chrome (`42px`)**: Telekinesis geometric mark, Back/Forward navigation (`<` `>`), primary view tabs (`Library`, `Downloads` with live badge, `Runners & Prefixes`, `Settings`), hardware/runtime pill (`RDNA 3 · FSR 4` / `Defender: Active`), `+ Add Repack` button, and Right Dock toggle.
- **Persistent Bottom Status Bar (`30px`)**: `Recent v` popover (5 most recent games with 1-click launch), center live `Downloads` status button, and active runner summary + `v0.1.0`.

## 3. Views

- **Library**: `44px` sub-header (`All Games`, `Installed`, `Installing`, `Favorites`, `Collections`, centered pill search, Grid/List toggle, `Filter & sort` popover), 6-column `2:3` cover grid (or high-density list), structured empty-state onboarding (drag-and-drop `.torrent`, inline `magnet:` resolve, `Scan Existing Game Folder`), and `310px` dockable right panel (`Inspector` | `Activity`).
- **Downloads & Infrastructure**: 65% left column (active pipeline queue, Dual-Proton Runner Manager, Prefix Deduplication readout) and 35% right telemetry card (dual `egui::Painter` area sparklines, collapsible `Performance details`, `Max Download`/`Max Upload` MB/s, global `Opt-In Seeding` toggle OFF by default, `Storage` capacity bars, and `Default install location`).
- **Runners & Prefixes / Settings**: Golden `_base_template` & per-prefix size readout, native Wine Dependency Manager modal, and global FitGirl/RAM/seeding defaults.
