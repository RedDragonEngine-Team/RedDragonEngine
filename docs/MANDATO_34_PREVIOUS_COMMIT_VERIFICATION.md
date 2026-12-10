# MANDATO 34 — Previous Commit Verification (WS00)

Verified on the current machine (i7-8700K / RTX 3060 12 GB) at the start of Mandato 34, before any code change.

| Commit | Present locally | Author / date | Subject | Diffstat |
| :--- | :---: | :--- | :--- | :--- |
| `fba35d5` | ✅ `commit` | Michele, 2026-12-10 17:56 +0100 | Mandato 33 Fase A-B (WS01-WS06, WS25) | 9 files, +1868 / −10 |
| `b102bb3` | ✅ `commit` | Michele, 2026-12-10 18:04 +0100 | Mandato 33 Fase C (WS05, WS21) | 14 files, +1470 / −1 |
| `3d6897c` | ✅ `commit` | Michele, 2026-12-10 18:39 +0100 | Mandato 33 Fase D-G | 28 files, +1134 / −25 |
| `99cf883` | ✅ `commit` (= `HEAD` at start) | Michele, 2026-12-10 18:44 +0100 | Mandato 33 Fase H reports | 19 files, +513 / −19 |

Method: `git cat-file -t <sha>` (all four return `commit`), `git log --oneline -15`, `git show --shortstat`.

## Findings

1. **All four Mandato 33 commits are present** and `HEAD` = `99cf883` on branch `main`.
2. The remote-tracking ref `origin/main` (`https://github.com/RedDragonEngine-Team/RedDragonEngine.git`) also points to
   `99cf883`. The Mandato 33 report states that no `git push` was performed from the Mandato 33 machine; the repository on
   this PC was therefore obtained from the remote after the commits had been published by some other means (outside the
   scope of this mandate). This is documented, not investigated further. **Mandato 34 performs no `git push`.**
3. Working tree at start: clean except an untracked `Saved/DragonVault/` directory (pre-existing, not created by Mandato 34, left untouched).
4. Mandato 33 benchmark artefacts tracked in git are present (`docs/benchmarks/mandato33/`, 35 files: slices, HDRI lab, RTX opt, debug views, shared path tracer).
5. **Not present on this machine** (git-ignored on the old machine, never versioned):
   - `Saved/ContentPacks/mandato32_cc0/` (91 CC0 / Khronos assets). Recovery path: the tracked, SHA-256-verified manifest
     `assets/manifests/mandato32_production_assets.json` lists the authoritative public URLs (Poly Haven CC0, Khronos
     glTF-Sample-Assets). The pack was re-downloaded with the existing script `tools/fetch_mandato32_assets.ps1`
     (manifest output redirected to `docs/benchmarks/mandato34/cc0_refetch_manifest.json` so the tracked manifest is not
     overwritten) and hashes compared — see the User Asset Inventory.
   - The Mandato 33 user asset folder (`C:\Users\Michele\Desktop\Asset 3D`, 11 files). These were user-local, licence-unknown
     assets and cannot be recovered; Mandato 34 uses the new user folder `D:\materiale-per-engine` instead. Scenes built
     in Mandato 33 around those files are therefore **not reproducible** here, and their numbers are not compared.
   - `Saved/DDC/` caches (rebuilt on demand).
6. No missing code was reconstructed. No commit was rewritten, reset or amended.
