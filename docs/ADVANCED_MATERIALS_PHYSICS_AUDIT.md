# Audit Advanced Materials, Physics, Destruction, Urban Environment & Audio

## Stato verificato

Questa tranche aggiunge profili SI per rame, plastica morbida, carta e cartone a
`engine_physics::materials`, oltre a classificarli nel modello meccanico esistente:
rame duttile, carta/cartone fibrosi e plastica morbida elastica. La matrice dei
contatti usa i loro coefficienti tramite la risoluzione generica già presente.
I profili sono valori iniziali di gameplay, non misure certificate di laboratorio.

La risposta fisica dei materiali assegnati agli attori raggiunge ora anche i
collider statici: la sincronizzazione usa attrito effettivo e restituzione del
materiale su AABB e TriMesh; la finestra Details applica subito i nuovi coefficienti ai
collider esistenti. I test verificano i coefficienti Rapier e dimostrano che una
superficie a basso attrito lascia scorrere un corpo piu a lungo di una ad alto attrito.

Il catalogo preesistente include già vetro comune/temperato/laminato, metalli,
legno, ceramica, gomma, asfalto asciutto/bagnato, terra, sabbia, erba, fango,
ghiaccio e neve. Esistono inoltre API di analisi impatti, danno progressivo,
budget detriti, meccanica dei materiali, audio spaziale e signage italiano.
La loro presenza nel codice non dimostra da sola che ogni evento di collisione
del gameplay attraversi una pipeline unica fino a danno, effetti e audio.

L'hook universale `physics.impact` ora include velocita lineari, masse, velocita
relativa, punto e normale di contatto, superfici assegnate e una stima SI
dell'impulso normale (massa ridotta per velocita relativa normale); include
anche l'impulso risolto quando Rapier lo rende disponibile nello stesso step.
I trigger indicano `is_sensor`. Il nuovo hook `physics.contact_force` espone la
forza di contatto Rapier e l'impulso integrato sul passo. Un test Rapier verifica
entrambi gli hook durante una collisione reale. `physics.contact_force` e un
flusso per passo sui contatti oltre soglia: `RigidBodyDesc` espone
`contact_force_threshold_n` (predefinita a 100 N), e i consumer devono evitare
di avviare un nuovo suono a ogni aggiornamento.
L'editor PIE consuma `physics.impact`: sceglie la superficie del corpo dinamico
e invia un MetaSound con gain/pitch scalati dalla velocita relativa. La
verifica corrente copre collegamento a build e mappatura del mixer; una sessione
PIE registrata e un controllo uditivo comparativo restano da fare.

## Verifica di questa tranche

- Test mirati dei profili aggiunti e della sweep veicolo contro un muro:
  superati.
- Test `engine_physics::test_gravity_and_impact`: geometria/materiali, stima
  dell'impulso e flusso di forza verificati su una collisione reale.
- `cargo check -p engine_gameplay -p engine_editor`: superato.
- Il test conferma densità relative e modelli meccanici; non pretende di
  validare deformazione o rottura runtime.

## Lacune ancora aperte

- I nuovi profili non sono ancora risorse editabili dall'editor e non hanno
  preview o strumenti di calibrazione.
- Il catalogo SI `engine_physics::MaterialKind` e le proprieta `PhysicalSurfaceProperties`
  restano separati: il collegamento runtime trasferisce attrito e restituzione,
  non densita, audio, frattura o danno.
- Le proprietà strutturali non sono tutte esposte come campi simulati; molti
  effetti visivi e audio dipendono da profili discreti.
- La matrice è estendibile con override via codice, ma non è ancora caricata da
  un catalogo di asset modificabile senza ricompilare.
- L'analisi impatti e il danno veicolo non sono ancora connessi a tutte le
  collisioni runtime di Metallari vs Truzzi. La sweep continua ora trasferisce
  an impulse based on reduced mass and relative speed to dynamic obstacles;
  new contacts damage body, engine and wheels, persist health on the entity
  component, display body health in the HUD, and reduce throttle/steering.
  Vehicle impacts now play a MetaSound selected from the contacted surface,
  with gain and pitch scaled by impact speed. Geometric deformation, localized
  component choice, VFX, and unified audio for other collision paths remain open.
- Le collisioni OBB continue dei veicoli e la risposta agli oggetti mobili sono
  integrate nel loop PIE. Una sweep OBB-capsule rileva anche i rig zombie, limita
  il movimento prima del contatto e inoltra danno, knockback, hit reaction e SFX
  al sistema di combattimento esistente. Gli altri actor non-player classificati
  come Character ricevono danno sul componente Health, impulso se possiedono un
  corpo dinamico, audio Flesh e l'hook `gameplay.vehicle_character_impact`.
  Reazioni animate generiche e collisione del veicolo con Remy a piedi restano
  aperte.
- Ragdoll fisico nel gameplay, deformazione visibile dei veicoli, distruzione
  runtime generalizzata, audio automatico per ogni impatto e benchmark completi
  CPU/GPU/memoria restano da integrare o misurare.

Perciò questo documento registra progresso e confini verificati, non dichiara
completato il mandato complessivo.
