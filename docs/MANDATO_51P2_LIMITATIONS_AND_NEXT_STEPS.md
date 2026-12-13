# MANDATO 51-P2 — LIMITAZIONI RESIDUE, VINCOLI TECNICI & PROSSIMI PASSI (`WS89`)

Il presente documento elenca con trasparenza ingegneristica le limitazioni intrinseche dell'asset sorgente e le esenzioni concordate con l'utente, evitando qualsiasi sovradichiarazione e preparando la roadmap verso il **Mandato 51-BIS** e le future pipeline di authoring geometrico.

---

## 1. Assenza di Separazione Geometrica delle Dita (`WS25` — Finger Rig)

- **Evidenza geometrica**: la mesh originale `Salvo_Ironclad.glb` (`10.895` vertici, `4.892` posizioni saldate, `1` singola isola manifold chiusa) modella entrambe le mani come volumi continui chiusi (tipo pugno/presa compatta), privi di interstizi geometrici tra indice, medio, anulare, mignolo e pollice, e lo scheletro glTF termina a `mixamorig:LeftHand` / `mixamorig:RightHand` (`24` joint).
- **Scelta tecnica conforme al mandato**: in osservanza al vincolo *"Non aggiungere ossa senza associarvi skin weights e animazioni realmente utilizzabili"*, non sono state iniettate 30 falangi procedurali su triangoli fusi (che avrebbero prodotto artefatti di stiramento inter-digitale).
- **Mitigazione implementata**:
  - Le 39 clip FBX v7700 della libreria condivisa (`assets/animations/mixamo/`) conservano tutte le **65 ossa complete di falangi** nel sorgente per i personaggi dotati di mani articolate, mentre `RetargetProfile::build_auto` esclude automaticamente le falangi quando il target termina a `Hand`, ereditando l'orientamento world-space dell'avambraccio così da mantenere il polso perfettamente allineato.
  - La presa sulla **Chitarra Explorer** utilizza il socket quaternionico calibrato su `RightHand` combinato con il solver **Two-Hand `LeftHand` IK** (`procedural_ik::apply_hand_ik`) ancorato a `left_hand_grip_local_offset = [0.0, 0.44, -0.01]`.
- **Evoluzione consigliata**: in fase di authoring geometrico dedicato (futura integrazione *Sculta* / *DragonModeler*, esplicitamente esclusa dal perimetro M51-P2), separare la topologia delle 5 dita per mano abilitando immediatamente le 30 tracce falangee già presenti nelle 39 clip `EngineMixamo`.

---

## 2. Topologia Watertight del Volto vs Blendshape FACS Completi (`WS14`, `WS26`, `WS60`)

- **Evidenza geometrica**: occhi, palpebre, sopracciglia e labbra appartengono all'unica superficie manifold continua del cranio (`3.312` triangoli nella fascia testa/capelli, `0` boundary edges, assenza di bulbi oculari o arcate dentarie separate e `0` morph target nel binario glTF originale).
- **Soluzione non distruttiva adottata**:
  - **Restauro texture 4K + Maschera Semantica a 14 Regioni** (`salvo_region_id.png`): separa a livello sub-pixel `Skin (1)`, `Eyes (2)`, `Eyebrows (3)`, `Lips (4)` e `Hair (5)` senza alterare UV o skinning, abilitando doppio highlight corneale, ombreggiatura facciale stabilizzata e SSS caldo nello shader `StylizedAnime`.
  - **Espressività scheletrica e secondaria**: pilotaggio combinato del 24° joint pesato `headfront` (`36` vertici facciali anteriori), di `Head` e di `Neck` tramite i **9 preset espressivi** (`CharacterExpressionPreset`) e la modulazione vocale durante i dialoghi (`DragonDialogue`).
- **Evoluzione consigliata**: quando sarà introdotto lo sculpting/retopology localizzato nel motore, separare bulbi oculari e cavità orale ed esportare set di morph target ARKit/FACS direttamente consumabili da `engine_animation::skinning::apply_morph_targets` (già operativo e testato).

---

## 3. Compressione Offline BC7 / KTX2 per Pacchetti Redistribuibili (`WS10`, `WS79`)

- **Stato attuale**: le mappe 4K restaurate (`salvo_basecolor_p2.png`, `salvo_normal_p2.png`) e le mappe 2K/4K PBR (`salvo_mr_p2.png`, `salvo_region_id.png`) vengono caricate dal pipeline Vulkan con generazione completa della catena mipmap ed occupano complessivamente ~`168 MiB` (sorgenti + runtime) mantenendo il budget VRAM dell'intera scena di Palermo entro ~`890–930 MiB` su RTX 3060 12 GB (`< 8%` della VRAM disponibile).
- **Evoluzione consigliata**: attivare in fase di cooking finale del pacchetto gold la transcodifica offline `BC7` (sRGB per BaseColor, Linear per Region/MR) e `BC5` (Normal XY) per dimezzare ulteriormente l'impronta VRAM quando saranno presenti decine di archetipi di personaggi distinti con texture 4K dedicate.

---

## 4. Esenzione Esplicita Soak Test di 60 Minuti (`WS86`)

- **Direttiva utente**: su istruzione diretta dell'utente durante la sessione operativa (*"non fare il soak test"*), il soak test continuo di 60 minuti previsto da `WS86` **non è stato eseguito**.
- **Copertura alternativa eseguita**:
  - Suite completa di regressione unitaria e di integrazione sui crate `engine_assets`, `engine_animation`, `engine_render`, `engine_physics`, `engine_gameplay`, `engine_editor` ed `engine_runtime` (`WS85`).
  - Stress test multi-personaggio reale su RTX 3060 da **1 fino a 100 personaggi scheletrici animati simultanei** (`1.000.000` di triangoli personaggio, `WS80`–`WS81`).
  - Registrazione integrale su Vulkan 1080p dello scenario gameplay completo in **35 step** (`WS82`), comprensivo di ciclo `Drop -> Pickup -> Draw -> Combat -> Play Guitar -> QuickSave (F5) -> QuickLoad (F9)`.
