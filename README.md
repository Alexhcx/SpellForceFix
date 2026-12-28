# SpellForceFix (`version.dll` Runtime Proxy)

A non-destructive, in-memory runtime fix for **SpellForce 3 Reforced** (`SF3ClientFinal.exe`), addressing unfair AI economy/unit spam, startup/compatibility issues (OneDrive, DirectInput, XInput controllers, Linux/Proton fonts), and verified Reforced main campaign quest/cutscene softlocks — without ever modifying the original Steam executable or `.pak` archives on disk.

## Features

All fixes are applied dynamically in RAM when `SF3ClientFinal.exe` launches and can be toggled individually in `SpellForceFix.ini`.

### AI Balance (Real Economy & Anti-Spam)

1. **`DisableFreeResources`** (`CAIFaction_TickAndFreeResources` @ `RVA 0x145115e`)
   - Disables the periodic free-resource injection (`FreeResMin`..`FreeResMax`) directly into AI sector HQs. AI factions must rely on their own real economy (workers and sectors).
2. **`MaxAIEconomyPercent`** (`CLevelInstance_GetEconomySpeedMultiplier` @ `RVA 0x179a940`, default `100`)
   - Runtime detour capping the effective AI economy/production/gathering/training speed multiplier (which originally scales up to 140%–300% on higher difficulties in Campaign and Skirmish). Never nerfs Easy AI (`< 100%`) and never affects human players.
3. **`DisableSiegeSpam`** (`CAITactics_EvaluateSiegeUnitCap` @ `RVA 0x1596a5d`, `CAIProduction_SelectUnitsToTrain` @ `RVA 0x15d13f2`)
   - Removes the doubled (`2x`) siege/artillery unit cap and halved (`0.5x`) siege priority cost on *Circle Mage* / *Spandau* difficulty.
4. **`DisableDoubleProductionBuildings`** (`CAIBuilder_CheckProductionBuildings` @ `RVA 0x15da612`)
   - Removes the `2x` barracks/military production building multiplier per sector on *Circle Mage* / *Spandau*.
5. **`DisableSpandauAggressionCheats`** (11 sites across `CAITactics_FormAttackWave`, `CAISquad_EvaluateDefenseThreat`, `CAITactics_UpdateAttackWaves`, `CAISquad_UpdateRegroupAndChainAttack`, `CAIBuilder_UpdateConstructionQueue`)
   - Removes *Spandau*-exclusive aggression cheats: `-25%` minimum attack threshold, `100%` army commit, `50%` underestimation of player defenses, continuous mid-attack reinforcement merging, regroup skipping / instant sector chain-attacking, and extra rush-build passes.
6. **`MaxSimultaneousFronts`** (`CAITactics_AllocateSquadSlot` @ `RVA 0x1597456` / `0x159745b`, default `4`)
   - Caps the maximum number of simultaneous tactical attack fronts per AI faction (up to `12` in vanilla; `4` = 3 internal slots + up to 4 tactical fronts = 7 total squad slots).
7. **`DisableOmniscience`** (`CAIAwareness_UpdateMapVision` @ `RVA 0x1446600`)
   - Disables continuous AI maphack (`Omniscience`) in Campaign and Skirmish while keeping initial map layout discovery intact.
8. **`DisableInfiniteStockpile`** (`CAIEconomy_ManageWorkersAndStockpile` @ `RVA 0x15a162a` / `0x15a169b`)
   - Makes AI factions respect normal sector stockpile limits (`CanStockpileInfiniteRes`).

### Stability, Startup, Controllers & Linux/Proton

9. **`FixOneDriveDocuments` / `CustomDocumentsDir`** (IAT Hook on `SHGetKnownFolderPath` @ `RVA 0x1e309a0`, used in `CSystem_GetDocumentsDir`)
   - Prevents an immediate `NULL`-pointer startup crash if `SHGetKnownFolderPath(FOLDERID_Documents)` fails, and automatically redirects saves/configs to `<GameDir>\UserData` if your Documents folder is synced inside OneDrive (local non-OneDrive Documents folders are left untouched).
10. **`FixDirectInputStartupFreeze`** (`CInput_InitDirectInput` @ `RVA 0x1ba88a4`)
    - Breaks the infinite busy-loop on `mouse->Acquire()` when `DIERR_INPUTLOST` (`0x8007001e`) occurs during startup (Steam/Discord overlays, Alt-Tab, or Proton).
11. **`FixXInputControllerDetection`** (`CInput_IsXInputGamepadConnected` @ `RVA 0x1c0896b`)
    - Checks `XINPUT_CAPABILITIES.Type == 1` (`+0x20`) instead of requiring `SubType == 1` (`+0x21`), fixing detection for DualSense, DS4, 8BitDo, Switch Pro, Steam Input, and Proton wrappers.
12. **`FixProtonFontRendering`** (`CDspFontRendererDX11_Render` @ `RVA 0x1c265dd` / `0x1c265f8`)
    - Switches Direct2D text antialiasing from `D2D1_TEXT_ANTIALIAS_MODE_DEFAULT` (ClearType) to `D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE` (`2`), fixing missing or garbled text under Wine/Proton.

### Reforced Main Campaign Quest & Cutscene Fixes

13. **`FixCutsceneSkipScriptCalls`** (`CCutScene_Stop` @ `RVA 0x13c1e50`, `CCutScene_End` @ `RVA 0x13bcb60`)
    - Flushes any remaining timeline `ScriptCall` events (`event_time >= cur_time`) once when a cutscene is skipped or ends, preventing softlocks caused by skipped spawns, gates, or immortality flags (Prologue `LC1_BaseCutscene`, *The Eye*, *Leafshade*, Finale).
14. **`FixCampaignScripts`** (`CScriptBuilder_AddSectionFromMemory` @ `RVA 0x2f5320`)
    - Applies surgical in-memory AngelScript fixes before compilation (zero `.pak` modifications on disk) for verified Reforced main campaign bugs:
      - **`map_001` (Prologue / Loyalist Camp):** Fallback spawn for `LC1_CampAttackers` in `OnCutsceneFinished_LC1_BaseCutscene` + fixed operator precedence in `OnSectorOwnerChanged_PlayerCastle`.
      - **`map_009` (Mulandir Defense):** Bounds guards (`.length() > 0`) on all `Spawn_NE/SW/SE_BarrierMage[0]` accesses so a missing mage cannot abort faction hostility and defense waves.
      - **`map_016` (Aonir's Blade — Return):** Fixes impossible enum check `GetTaskState(...) == Active && == Unfinished` (`IsTaskActive(...) == true && == Unfinished`), fixes wrong faction ID (`1` -> `0`) on `OnCutsceneFinished_AB2_FinishedMapIntro`, guards `AB2_FalconSupplySoldier[0]` before gate unlock / Arenor dialogue, and fixes `GetDescriptionName()` -> `FindEntityName()` on Sectors 6 & 7 `Destroyed` events.
      - **`map_021` (The Eye — Overworld):** Bidirectional `Godstone_Castle <-> Godstone_Start` link detection + listener on both Godstones + bounds guard on `EY3_Spawn_VillageAbomination[0]`.
      - **`map_035` (The Eye — Isamo's Lab / Andra's Chamber):** Unregisters both `OnDamaged_Lacaine` and `OnDamaged_Avatar` on `CutsceneHarbringerFightFinished` to prevent double-triggering the ending cutscene/travel.

> **Note on existing saves:** SpellForce 3 embeds compiled `Level.as` bytecode inside save files the first time you enter a map. `FixCampaignScripts` takes effect on **fresh map entries** (or when loading a save from before entering that map), whereas `FixCutsceneSkipScriptCalls` and all AI/stability fixes take effect immediately on any save.

## Installation

### Prebuilt Release
1. Download `SpellForceFix-v1.0.0-win64.zip` from the [Releases](https://github.com/Alexhcx/SpellForceFix/releases) page.
2. Extract `version.dll` and `SpellForceFix.ini` into your SpellForce 3 directory (the same folder as `SF3ClientFinal.exe`, e.g. `...\steamapps\common\SpellForceThree`).
3. Launch **SpellForce 3** normally via Steam.
4. Check `SpellForceFix.log` in the game folder — you should see `Summary: 29 applied, 0 skipped/failed.`

Other executables in the game folder (`DataEditor.exe`, `SF3LevelEditor.exe`, `SF3LegacyLauncher.exe`) are automatically ignored in pure pass-through mode.

### Configuration
Edit `SpellForceFix.ini` in the game directory and restart the game to toggle any feature or adjust `MaxAIEconomyPercent` / `MaxSimultaneousFronts` / `CustomDocumentsDir`.

### Uninstallation
Delete `version.dll` (and optionally `SpellForceFix.ini` / `SpellForceFix.log`) from your game directory, or run `.\install.ps1 -Uninstall`. `SF3ClientFinal.exe` and `.pak` archives are never modified on disk.

## Building from Source

Requires only **Rust (`x86_64-pc-windows-msvc`)** — no Visual Studio or Windows SDK `.lib` files required (built as `#![no_std]` using `raw-dylib` imports and Rust's bundled `rust-lld.exe`).

```powershell
.\install.ps1
```

You can also pass a custom game path:

```powershell
.\install.ps1 -GameDir "C:\Games\SpellForceThree"
```

## License

This project is licensed under the **GNU General Public License v3.0 (GPL-3.0-or-later)** — see [LICENSE](LICENSE) for full details.

```text
SpellForceFix  Copyright (C) 2026  alexhcx
Contact: ale.df.hc@gmail.com
```
