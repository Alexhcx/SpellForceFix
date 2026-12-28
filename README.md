# SpellForceFix (`version.dll` Runtime Proxy)

Correção em memória RAM para a IA agressiva e com spam de unidades de **SpellForce 3** (`SF3ClientFinal.exe`), sem modificar o executável original da Steam.

## O que o fix corrige (descoberto via engenharia reversa no Ghidra)

1. **`DisableFreeResources`** (`CAIFaction_TickAndFreeResources` / `RVA 0x145115e`)
   - Desativa o gerador periódico que injetava recursos gratuitos (`FreeResMin`..`FreeResMax`) direto nos QGs dos setores da IA. A IA passa a depender da economia real.
2. **`MaxAIEconomyPercent`** (`CLevelInstance_GetEconomySpeedMultiplier` / `RVA 0x179a940`, padrão `100`)
   - Hook em memória que limita o multiplicador efetivo de economia/produção/coleta/velocidade de trabalhadores das facções de IA (Campanha + Skirmish, onde chegava a 140%–300%). Nunca reduz IAs fáceis (`< 100%`) e nunca afeta jogadores humanos.
3. **`DisableSiegeSpam`** (`CAITactics_EvaluateSiegeUnitCap` / `RVA 0x1596a5d` e `CAIProduction_SelectUnitsToTrain` / `RVA 0x15d13f2`)
   - Remove o limite dobrado (`* 2`) e o custo de prioridade reduzido pela metade (`/ 2`) para unidades de cerco/artilharia na dificuldade `Spandau` (*Circle Mage* / *Insane*).
4. **`DisableDoubleProductionBuildings`** (`CAIBuilder_CheckProductionBuildings` / `RVA 0x15da612`)
   - Remove a duplicação (`* 2`) de quartéis e oficinas militares por setor no `Spandau`.
5. **`DisableSpandauAggressionCheats`** (11 pontos em `CAITactics_FormAttackWave`, `CAISquad_EvaluateDefenseThreat`, `CAITactics_UpdateAttackWaves`, `CAISquad_UpdateRegroupAndChainAttack`, `CAIBuilder_UpdateConstructionQueue`)
   - Remove os cheats exclusivos da dificuldade 4 (*Spandau*): redução de 25% na força mínima de ataque, envio de 100% das forças, subestimação de 50% das defesas do jogador, fusão contínua de reforços em ataques ativos, pulo de reagrupamento / encadeamento instantâneo de ataques e passes extras de rush-build.
6. **`MaxSimultaneousFronts`** (`CAITactics_AllocateSquadSlot` / `RVA 0x1597456` e `0x159745b`, padrão `4`)
   - Limita o máximo de grupos táticos simultâneos por facção de IA (no original chegava a 12 frentes simultâneas; com `4`, a IA mantém 3 slots internos + até 4 frentes táticas = 7 slots totais).
7. **`DisableOmniscience`** (`CAIAwareness_UpdateMapVision` / `RVA 0x1446600`)
   - Zera o maphack (`Omniscience`) contínuo da IA em Campanha e Skirmish, mantendo a varredura estrutural inicial do mapa intacta.
8. **`DisableInfiniteStockpile`** (`CAIEconomy_ManageWorkersAndStockpile` / `RVA 0x15a162a` e `0x15a169b`)
   - Faz a IA respeitar limites normais de estoque dos setores (`CanStockpileInfiniteRes`).
9. **`FixOneDriveDocuments` / `CustomDocumentsDir`** (IAT Hook em `SHGetKnownFolderPath` / `RVA 0x1e309a0`, usado em `CSystem_GetDocumentsDir`)
   - Corrige crash imediato de ponteiro `NULL` na inicialização caso `SHGetKnownFolderPath(FOLDERID_Documents)` falhe, e redireciona automaticamente para `<PastaDoJogo>\UserData` se a pasta Documentos estiver sincronizada no OneDrive (mantendo pastas locais normais intocadas).
10. **`FixDirectInputStartupFreeze`** (`CInput_InitDirectInput` / `RVA 0x1ba88a4`)
    - Elimina o loop infinito em `mouse->Acquire()` quando `DIERR_INPUTLOST` (`0x8007001e`) ocorre no carregamento (overlays Steam/Discord, Alt-Tab ou Proton).
11. **`FixXInputControllerDetection`** (`CInput_IsXInputGamepadConnected` / `RVA 0x1c0896b`)
    - Corrige a checagem de `XINPUT_CAPABILITIES.SubType == 1` (`+0x21`) para `Type == 1` (`+0x20`), permitindo reconhecer DualSense/DS4/8BitDo/Switch Pro/Steam Input e wrappers do Proton.
12. **`FixProtonFontRendering`** (`CDspFontRendererDX11_Render` / `RVA 0x1c265dd` e `0x1c265f8`)
    - Troca `D2D1_TEXT_ANTIALIAS_MODE_DEFAULT` (ClearType) por `D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE (2)`, corrigindo fontes invisíveis/corrompidas no Wine/Proton.
13. **`FixCutsceneSkipScriptCalls`** (`CCutScene_Stop` / `RVA 0x13c1e50` e `CCutScene_End` / `RVA 0x13bcb60`)
    - Executa qualquer evento `ScriptCall` pendente da timeline ao pular ou concluir uma cutscene, evitando softlocks de spawn/portões/imortalidade ao pular cutscenes (Prólogo, *The Eye*, *Leafshade*, Final).
14. **`FixCampaignScripts`** (`CScriptBuilder_AddSectionFromMemory` / `RVA 0x2f5320`)
    - Aplica correções cirúrgicas em memória nos scripts AngelScript da campanha principal Reforced (`map_001`, `map_009`, `map_016`, `map_021`, `map_035`) antes da compilação, sem modificar nenhum `.pak` em disco.

## Instalação / Desinstalação

- **Instalar / Recompilar:** execute `.\install.ps1` neste diretório.
  - Copia `version.dll` e `SpellForceFix.ini` para `D:\SteamLibrary\steamapps\common\SpellForceThree`.
  - O `SF3ClientFinal.exe` nunca é alterado no disco.
  - Outros executáveis da pasta (`DataEditor.exe`, `SF3LevelEditor.exe`, `SF3LegacyLauncher.exe`) são ignorados automaticamente e funcionam em modo pass-through puro.
- **Configurar:** edite `SpellForceFix.ini` na pasta do jogo e reinicie o jogo.
- **Verificar:** abra `SpellForceFix.log` na pasta do jogo após iniciar o jogo pela Steam.
- **Desinstalar:** execute `.\install.ps1 -Uninstall` ou apague `version.dll` da pasta do jogo.

## Licença

Este projeto é distribuído sob a licença **GNU General Public License v3.0 (GPL-3.0-or-later)** — veja [LICENSE](LICENSE) para detalhes.

```text
SpellForceFix  Copyright (C) 2026  alexhcx
Contact: ale.df.hc@gmail.com
```
