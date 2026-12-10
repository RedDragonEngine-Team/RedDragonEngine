# Mandato 35 — Hardware Capability & Storage Matrix (WS00 / Sez. 2)

Rilevamento automatico eseguito il 2026-12-10 all'avvio del Mandato 35 tramite `nvidia-smi`, WMI (`Win32_Processor`, `Win32_OperatingSystem`), `Get-PSDrive` e `vulkaninfo` (`1.4.341`).

## 1. Macchina di Sviluppo Attuale

| Componente | Valore Rilevato | Implicazioni Operative per M35 |
|---|---|---|
| **Sistema Operativo** | Windows 11 Home (Build 26300) | WDDM attivo; riserva VRAM OS ≥15% obbligatoria (`VramBudgetProfile::Tier12Gb`). |
| **CPU** | Intel Core i7-8700K @ 3.70 GHz (6 core / 12 thread) | Single-thread ~2× più lento del Ryzen 9 9900X storico; fondamentale ridurre il lavoro CPU per-frame e il flattening RTX (`WS21`–`WS26`). |
| **RAM** | 32 GB DDR4-2667 | Capienza ampia per cooking/import di scan da 1M tris e texture 8K, con rilascio esplicito post-upload. |
| **GPU** | **NVIDIA GeForce RTX 3060 12 GB** (`0x2504`, GA106, 28 RT Cores Gen2) | `12288 MiB` fisici (`1544 MiB` usati da processi desktop all'avvio probe, `10572 MiB` liberi, `39 °C`), `11.08 GiB` budget Vulkan `DEVICE_LOCAL`. |
| **Driver / Vulkan** | NVIDIA `610.88` / Vulkan `1.4.341` | Supportati `VK_KHR_ray_query`, `VK_KHR_acceleration_structure` (inclusa compaction `ALLOW_COMPACTION`), `bufferDeviceAddress`, `descriptorIndexing`, `timelineSemaphore`, `synchronization2`, `VK_EXT_memory_budget`. |
| **Bus & BAR** | PCIe Gen3 x16 (idle Gen1 x16 power-save), **Resizable BAR NON attivo** (finestra BAR `214 MiB`) | Vietato assumere grandi heap `HOST_VISIBLE | DEVICE_LOCAL`; usare upload staging e ridurre drasticamente i byte caricati tramite BLAS condivisi (`WS21`). |
| **Validation Layers** | `VK_LAYER_KHRONOS_validation` `1.4.370` in `Saved/Tools/vvl/` (`VK_ADD_LAYER_PATH`) | Disponibili senza UAC per core, sync e best-practices validation (`WS43`). |

## 2. Monitoraggio Critico dello Spazio Disco

| Unità | Usato | Libero | Contenuto Principale | Politica M35 |
|---|---:|---:|---|---|
| **`C:` (NVMe 1 TB)** | `914.82 GB` | **`15.71 GB`** | Repo, `target/` (`55.89 GB`), `Saved/` (`5.02 GB`), `docs/benchmarks/` (`0.73 GB`) | **CRITICO**: riutilizzare build incrementali `--release --offline`; non duplicare binari pesanti su `C:`; non cancellare file utente; limitare DDC/artefatti temporanei ridondanti. |
| **`D:` (SATA SSD 500 GB)** | `169.15 GB` | **`296.61 GB`** | `D:\materiale-per-engine` (`5.891 GiB`, **280 file**) | **RIGOROSAMENTE SOLA LETTURA**: nessuna scrittura, modifica o rinomina. |

## 3. Compatibilità Multi-GPU e Fallback
- Tutte le nuove funzionalità M35 (BLAS condivisi, TLAS multi-istanza, compaction, shader specialization, color management, `KHR_lights_punctual`) mantengono piena compatibilità sia verso l'alto (**Ryzen 9 9900X + RTX 5060 Ti 16 GB** `Tier16Gb`) sia verso GPU prive di Ray Query hardware tramite feature detection Vulkan e fallback automatico al percorso Raster unificato.
