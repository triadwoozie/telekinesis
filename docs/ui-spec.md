# Telekinesis UI Specification

## 1. Visual Tokens (Adapted from Dōri)

- **Chrome Background**: `#18181a`
- **Panel / Card Surface**: `#1f1f23`
- **Elevated / Hover Surface**: `#303030`
- **Recessed Canvas**: `#141518`
- **1px Border**: `#38383c`
- **Primary Accent**: `#1269cc`
- **Secondary Accent**: `#6d9ac7`
- **Hover Focus / Active Highlight**: `#51eefc`
- **Primary Text**: `#ffffff` / `#e6e6eb`
- **Muted Text**: `#8e8e93`
- **Corner Rounding**: Maximum `4px` (`CornerRadius::same(4)`)
- **Icons**: Custom `egui::Painter` Adwaita-style vector icons. Zero emojis.

## 2. Top Navigation Bar

- Compact Dōri-style header (`42px` height, `#18181a` background, `1px` bottom border `#38383c`).
- View tabs: `Library`, `Downloads`, `Settings`.
- Search filter input.
- Primary `#1269cc` `+ Add Repack` button.

## 3. Library View (7-Column Cover Grid)

- 7-column grid of `600x900` (`2:3` aspect ratio) vertical covers, `4px` corner rounding, `10px` spacing.
- `1px` `#51eefc` hover focus border.
- Thin bottom install progress bar on active jobs.
- Subtle `FSR 4` and `Running` status indicators on hover.
- Clicking a card opens a right-hand detail drawer for:
  - `Play` / `Stop`
  - Runner selection (`GE-Proton10-26`, `Proton-CachyOS`, rollback)
  - FSR 4 (`RDNA 4`, `RDNA 3`, `Indicator`, `MLFG`), Gamescope, and MangoHud flags
  - Dependencies tab (Add/Remove native Wine dependencies)
  - Build Snapshots tab (`reflink_copy` snapshot & rollback)

## 4. FitGirl Pre-Flight Modal

- Centered Dōri-style modal (`#1f1f23` card, `1px` `#38383c` border, `4px` rounding).
- Displays resolved game title, total selected download size, and target drive free space.
- Checkbox: `[x] Use Temporary Staging Directory (Auto-delete installer files after setup)` with staging and install path pickers.
- RAM limit dropdown (`Auto (2 GB)`, `2 GB`, `4 GB`, `Uncapped`).
- Master checkbox: `[ ] Select All Languages & Optional Packs`, inline summary (`English selected · 42.1 GB`), and collapsed-by-default disclosure toggle `> Filter files` expanding Languages and Optional Content checklists with individual file sizes.
- Clicking `Install` closes the modal and starts the unattended pipeline.

## 5. Downloads & Infrastructure View (Two-Column Split)

- **Left Column (65%)**: Active install pipeline cards (stage progress, ETA, Pause/Cancel, per-torrent Seed toggle), Proton Runner Manager (`GE-Proton10-26` + `Proton-CachyOS` update/rollback), and Prefix Storage deduplication readout.
- **Right Sidebar Card (35%)**: Real-time `egui::Painter` sparkline graphs for Download (MB/s), Write / Unpack (MB/s), and Upload (MB/s); collapsible `Performance details >` section; Max Download / Max Upload rate inputs; global Opt-In Seeding toggle (default OFF) + ratio cap; and storage drive capacity bars with default install/staging path pickers.
