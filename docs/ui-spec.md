# Telekinesis UI Specification

Telekinesis's desktop interface (`crates/tk-ui`) is built on **Dōri's installer (`douri-installer`)** frameless window base and **Phosphor Icons** (`egui-phosphor`), combined with **LongshotLauncher (`9b3d202b`)** card density, **Astryx** surface/control discipline, and the 7-column library layout from `stack-center-v8-1280w.webp`.

## 1. Module Structure (`crates/tk-ui/src/`)

- `theme.rs`: Dark slate surfaces (`#101114`, `#141519`, `#18191e`, `#1f2026`, `#25272e`), `1px` `#2c2f38` borders, `#1269cc` / `#51eefc` accents, Dōri high-contrast white primary button (`#ffffff`), and `6px`/`8px`/`255px` rounding.
- `icons.rs`: Phosphor icon font registration (`phosphor`, `phosphor-fill`, `phosphor-bold`) via `egui-phosphor`. Zero emojis.
- `widgets.rs`: Dōri & Astryx-translated controls (`dori_white_button`, `primary_button`, `secondary_button`, `top_nav_pill`, `icon_button`, `caption_circle_button`, `sub_tab`, `pill_search_bar`, `checkbox`, `toggle_switch`, `disclosure_row`, `progress_bar`, `dual_area_sparkline`, `badge_pill`).
- `view_model.rs`: Pure, unit-tested UI state and filtering/sorting logic (`NavHistory`, `LibraryCategory`, `ViewMode`, `SortBy`, `LibraryFilter`, `PreFlightState`, `filter_and_sort_games`, `recent_games`).
- `backend.rs`: Dedicated Tokio runtime communicating with `egui` via bounded `mpsc` channels and `egui::Context::request_repaint()`.
- `app.rs`: Frameless launcher shell, 7-column cover grid, slide-over Game Inspector drawer, FitGirl Pre-Flight modal, Downloads 2-column telemetry view, Runners & Prefixes view, and Settings view.

## 2. Shell & Layout

- **Top Chrome (`44px`)**: Draggable frameless titlebar with `<` `>` navigation, pill tabs (`Library`, `Downloads`, `Runners & Prefixes`, `Settings`), hardware/runtime pill, and Dōri circular `Minimize`/`Maximize`/`Close` caption buttons.
- **Library View**: Sub-header with category tabs (`All Games`, `Installed`, `Installing`, `Favorites`, `Collections`), centered pill `Search library` input, `Scan Folder` / `Grid` / `List` buttons, and `Filter and sort` pill with active filter badge; full-width 7-column `2:3` cover grid (no permanent Social/Chats sidebar); slide-over `Game Inspector` drawer on card click.
- **Persistent Bottom Bar (`34px`)**: `Recent v` popover (5 most recent games), center `Downloads` live status button, version readout (`Telekinesis 0.1.0`), and `+ Add Repack` button.
