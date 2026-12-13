# MANDATO 53 — REDDRAGONENGINE & METALLARIVSTRUZZI
## Passaggio di Consegne, Consolidamento Personaggi/Animazioni/Combat & Direzione Artistica Anime

---

## 0. CONTESTO, HARDWARE E REGOLE OBBLIGATORIE SUI 2 REPOSITORY

Stai subentrando sul progetto **RedDragonEngine + MetallariVsTruzzi** (post Mandato 52) utilizzando la **NVIDIA RTX 5060 Ti**.

### ATTENZIONE — ESISTONO DUE REPOSITORY GITHUB SEPARATI
1. **Engine (`RedDragonEngine`)**: `https://github.com/RedDragonEngine-Team/RedDragonEngine.git`
   - Percorso locale tipico: `...\RedDragonEngine`
   - Branch `main`: `3a743dd` (chiusura Mandato 52)
   - Branch attivo in corso (`feature/mandato-52bis-character-animation-combat-polish`): `03c77e7` (include fix su nested hips, piedi piantati, audit deformazioni NPC, attack facing e gaits)
2. **Gioco (`MetallariVsTruzzi`)**: `https://github.com/marcocostanza/MetallariVsTruzzi.git`
   - Percorso locale tipico: `...\RedDragonEngine\projects\MetallariVsTruzzi`
   - Branch `main`: `7bb435d` (chiusura Mandato 52)
   - Branch attivo in corso (`feature/mandato-52bis-character-animation-combat-polish`): `add965f` (include skin profiles NPC, test regressione clip e ciclo run nativo per sprint)

> **Nota importante per partire**: verifica prima se partire direttamente da `feature/mandato-52bis-character-animation-combat-polish` (che contiene già i primi fix post-M52 sulle animazioni/deformazioni) e poi integrare tutto su `main` a fine lavori.

### Stato Attuale (Fine Mandato 52)
- Tutti e 6 i personaggi Meshy (`Lorenzo`, `Persona`, `Metalhead_Friend`, `Truzzo 1`, `Truzzo 2`, `Nicolò`) sono importati, visibili in Editor/PIE/Standalone e registrati nel `CharacterRegistry` (i 3 slot futuri `Andrea`, `Davide`, `Salvatore` restano riservati).
- Loop completo della prima demo giocabile attivo: Lorenzo spawna **disarmato**, parla con Dario, combatte i truzzi, trova e raccoglie la **Chitarra Explorer** nel mondo, la equipaggia/suona/usa in combattimento, affronta il boss Nicolò (3 fasi) e salva/ricarica (`[F5]`/`[F9]`).
- Suite di test workspace: **838/838 test passati**, soak test 30 minuti completato senza crash (`64.94 FPS` medi su RTX 3060), benchmark 1080p `66.52 FPS` medi.

### Regole Git & Architettura (NON negoziabili)
- **Pubblicazione continua su GitHub**: man mano che completi blocchi di lavoro funzionanti e testati, **committa e fai `git push` su ENTRAMBI i repository** (engine e gioco separatamente), così che il lavoro sia sempre sincronizzato e mai bloccato solo in locale.
- **Separazione Engine / Gioco**: tutte le correzioni generiche (retargeting, Foot IK, animazioni, combat framework, collisioni, shader anime, materiali, lighting) vanno in `RedDragonEngine` in modo data-driven e riutilizzabile. Zero hardcoding specifico di *MetallariVsTruzzi* nei crate dell'engine.
- **Zero scorciatoie**: verifica ogni fix **giocando realmente** (Editor PIE e Standalone) con input reali, non fidarti solo di test unitari o screenshot statici.
- **Preservare quanto già funziona**: non rompere lo spawn disarmato di Lorenzo, il pickup nel mondo della Chitarra Explorer, la visibilità di tutti e 6 i personaggi, il salvataggio `[F5]`/`[F9]` e la suite di test workspace (`838` test).

---

## FASE 1 (PRIORITÀ ASSOLUTA) — PERSONAGGI, DEFORMAZIONI, ANIMAZIONI, COMBAT, COLLISIONI & SKILL

Non passare alla Fase 2 finché i personaggi non si muovono, combattono e interagiscono in modo fluido, naturale e senza difetti evidenti.

### 1.1 Fix Definitivo Deformazioni, Gambe, Piedi & Foot IK
- Ispezionare in gioco reale tutte le animazioni su **Lorenzo** e sugli altri 5 personaggi (`Persona`, `Metalhead_Friend`, `Truzzo 1`, `Truzzo 2`, `Nicolò`).
- Eliminare definitivamente:
  - **Deformazioni su gambe, piedi, caviglie, ginocchia, bacino, spalle e gomiti**.
  - **Piedi che si alzano / galleggiano** o sprofondano nel terreno in base all'animazione.
  - **Effetto scivolamento (foot sliding)** o gambe che restano bloccate/immobili durante camminata, corsa e sprint.
- Verificare e rifinire `crates/engine_animation/src/retarget.rs`, `crates/engine_animation/src/procedural_ik.rs` (`FootPlacementIkSolver`), `crates/engine_animation/src/root_motion.rs` e il controller in `crates/engine_runtime/src/main.rs`.
- Controllare la coerenza di `stride-matching`, velocità del controller e transizioni (`Idle -> Walk -> Run -> Sprint -> Stop`, `Jump -> Fall -> Land`).

### 1.2 Qualità Completa di Tutte le Animazioni Integrate
Verificare e correggere una per una tutte le animazioni in gioco reale:
- **Locomozione**: Idle, Camminata, Corsa, Sprint, Strafe, Salto, Caduta, Atterraggio, Schivata.
- **Combattimento disarmato**: Pugni (jab, cross, gancio, pesante), Calci, Combo, Parata/Bloccaggio (`RMB`/`Ctrl`), Hit reaction direzionali, Knockback/Knockdown, Morte.
- **Chitarra Explorer**: Raccolta da terra (`[E]`), Estrazione/Rinfodero (`[Q]`), Idle/Corsa armati, Attacchi con chitarra, **Suonare la chitarra (`[G]`)**, Rilascio (`[X]`).
- **Nota tecnica**: `Lorenzo_Meshy75.glb` ha 24 ossa Mixamo **senza ossa delle dita (`finger_joints_count: 0`)**; compensare correttamente con orientamento mano/polso e socket calibrati.

### 1.3 Combat System & AI Nemici
- Rendere il combattimento reattivo, leggibile e divertente:
  - Hit window fisiche precise (danno applicato solo quando il colpo raggiunge il bersaglio).
  - Combo fluide con input buffering e cancellazione/recovery puliti.
  - Parata, schivata con i-frames e gestione stamina bilanciate.
  - Hit reaction, hitstop, camera shake moderato, audio d'impatto e numeri danno ben leggibili.
  - Lock-on (`[Tab]`) stabile senza agganci su entità morte o civili.
  - Bilanciamento AI dei Truzzi (coordinazione attacchi) e delle 3 fasi del Boss **Nicolò**.

### 1.4 Collisioni, Fisica & Camera
- Calibrare capsule collider, step height e ground detection su tutti e 6 i personaggi (rispettando le diverse stazze, es. Nicolò più imponente).
- Eliminare compenetrazioni con edifici, muri, marciapiedi, scale di Piazza Noce e tra personaggi durante il combattimento.
- Verificare che la camera non attraversi muri o personaggi e mantenga sempre leggibile l'azione.

### 1.5 Skill del Personaggio (`[1]`–`[4]`)
- Verificare e rendere pienamente visibili, chiare e soddisfacenti tutte le skill (`Heavy Punch`, `Guitar Strike`, `Guitar Shockwave`, `Scream of the Damned`):
  - **Visibilità HUD**: icone dedicate, tasto associato (`1`–`4`), stato pronto/cooldown, costo energia/stamina, banner/feedback di attivazione.
  - **Visibilità in-world**: animazione coerente, VFX (onde d'urto, scie, flash anime), audio dedicato e danno/effetto reale sui nemici.

---

## FASE 2 — GRAFICA, TEXTURE, MATERIALI & ILLUMINAZIONE IN STILE ANIME (METALLARI VS TRUZZI)

Una volta consolidata e committata/pushata la Fase 1 su entrambi i repository, procedere con il salto di qualità visivo orientato specificamente allo **stile Anime 3D cinematografico** di *MetallariVsTruzzi* (sfruttando la RTX 5060 Ti senza perdere fluidità sulle RTX 3060).

### 2.1 Shader & Rendering Anime dei Personaggi
- Perfezionare lo shading anime nel renderer Vulkan canonico (senza creare un secondo renderer):
  - **Cel shading / Shadow ramp** puliti e controllati (zero bande tremolanti o effetto "filtro cartoon" piatto).
  - **Pelle e volto**: tonalità calde e naturali, niente effetto plastica/ceramica, ombre del volto pulite anche nei primi piani dei dialoghi.
  - **Capelli**: highlight anisotropici stilizzati, separazione delle ciocche, rim light.
  - **Abbigliamento metal**: giacca di pelle nera, pantaloni, anfibi, catene e borchie leggibili anche di notte (roughness/normal corrette, niente effetto plastica lucida).
  - **Outline selettivi**: stabili temporalmente, spessore adattivo alla distanza, applicati dove servono senza sporcare volto, capelli o edifici.

### 2.2 Texture, Materiali & Ambiente di Palermo (Stile Anime)
- Migliorare materiali e texture di Piazza Noce e delle strade circostanti in coerenza con lo stile anime del gioco:
  - Asfalto, basolato, marciapiedi, facciate, intonaci, serrande, insegne e arredo urbano.
  - Ridurre tiling ripetitivo, correggere roughness uniformi/color space errati, rifinire riflessi e superfici bagnate/pozzanghere dove appropriato.
  - Mantenere forte contrasto visivo e separazione cromatica tra personaggi, nemici, effetti e sfondo urbano.

### 2.3 Illuminazione, Color Grading & HUD Metal Anime
- Calibrare i preset di illuminazione anime (in particolare **Daylight**, **Golden Hour**, **Night**, **Urban Neon**, **Concert**, **Combat**, **Dialogue**):
  - Key/Fill/Rim light sui personaggi per tenerli sempre leggibili anche nelle scene notturne o al neon.
  - Color grading curato, bloom controllato, neri mai completamente chiusi e niente sovraesposizione del volto.
- Rifinire l'HUD *Metal Anime* in DragonUI (proporzioni corrette a 1080p/1440p, ritratti, barre HP/Energia, barra Skill `[1]`–`[4]`, minimappa e dialoghi).

---

## FASE 3 — VERIFICA FINALE, PRESTAZIONI & SINCRONIZZAZIONE GITHUB

Prima di chiudere ogni milestone e a fine mandato:
1. **Test automatici**: eseguire `cargo test` sull'intero workspace (`0` fallimenti, zero regressioni).
2. **Parità Editor / PIE / Standalone**: verificare che Dragon Editor, PIE e la build Standalone carichino gli stessi personaggi, materiali, animazioni e skill.
3. **Prestazioni**: validare target fluido (≥ 60 FPS a 1080p/1440p su RTX 5060 Ti, mantenendo compatibilità ≥ 60 FPS a 1080p su RTX 3060) senza leak di VRAM/RAM.
4. **Commit & Push su GitHub**: verificare `git status` su **entrambi** i repository (`RedDragonEngine` e `MetallariVsTruzzi`), committare con messaggi chiari e fare `git push origin main` (o sul branch concordato) su entrambi i repo.
