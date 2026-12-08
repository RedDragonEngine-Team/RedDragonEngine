# Audit Advanced Materials, Physics, Destruction, Urban Environment & Audio

## Stato verificato

Questa tranche aggiunge profili SI per rame, plastica morbida, carta e cartone a
`engine_physics::materials`, oltre a classificarli nel modello meccanico esistente:
rame duttile, carta/cartone fibrosi e plastica morbida elastica. La matrice dei
contatti usa i loro coefficienti tramite la risoluzione generica già presente.
I quattro profili sono preset selezionabili nella `MaterialLibrary` usata
dall'editor. `MaterialKind::from_surface_type` li collega ai profili SI; la
creazione di un corpo da materiale usa densità in kg/m³ e volume geometrico
esatto per calcolare la massa. I profili sono valori iniziali di gameplay, non
misure certificate di laboratorio.

La risposta fisica dei materiali assegnati agli attori raggiunge ora anche i
collider statici: la sincronizzazione usa attrito effettivo e restituzione del
materiale su AABB e TriMesh; la finestra Details applica subito i nuovi coefficienti ai
collider esistenti. I test verificano i coefficienti Rapier e dimostrano che una
superficie a basso attrito lascia scorrere un corpo piu a lungo di una ad alto attrito.
Le entitÃ  con tag `PhysicsDynamic` ora vengono sincronizzate come corpi dinamici
AABB invece che come statici; se il tag viene applicato dopo la prima sync, il
corpo statico viene ricreato con massa, attrito e restituzione del materiale
assegnato. La prova d'integrazione verifica massa SI e caduta con Rapier. Le
mesh dinamiche complesse continuano a usare collider AABB per rispettare i limiti
del backend sui TriMesh dinamici.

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

Il Material Editor espone yield MPa, energia di frattura, fragilità e assorbimento
energetico in `StructuralMaterialProperties`; i documenti senza il nuovo campo
continuano a caricarsi con valori di default. `PhysicalMaterial::from_core_material`
trasferisce le impostazioni al profilo SI. Le collisioni Rapier pubblicano ora
`physics.impact_report`, accumulano `ImpactDamage` e `LastImpactOutcome` sulle
entità e inviano `physics.fracture` quando la classificazione è shatter. I due
hook di report/frattura sono inoltrati anche ai Blueprint tramite Event On Hook.

La registrazione dei collider dei livelli packaged è stata collegata anche al
runtime standalone: una sync material-aware avviene prima e dopo Blueprint
`BeginPlay`, includendo gli attori con mesh creati all'avvio senza scansioni per
frame. Il test di runtime controlla la prima registrazione e l'idempotenza della
sync. Gli spawn successivi a `BeginPlay` richiedono ancora un hook incrementale,
e un playtest packaged con impatti/audio/VFX resta da verificare.

## Verifica di questa tranche

- Test mirati dei profili aggiunti e della sweep veicolo contro un muro:
  superati.
- Test `engine_physics::test_gravity_and_impact`: geometria/materiali, stima
  dell'impulso e flusso di forza verificati su una collisione reale.
- Test di conversione `PhysicsDynamic` statico→dinamico, massa materiale e
  caduta libera su collider sincronizzati: superato.
- Test dei preset core/SI e della massa rame da volume: superati.
- Test di compatibilità dei materiali salvati e override dell'energia di
  frattura, snervamento e assorbimento energetico nell'analisi: superati.
- `physics.impact_report` e persistenza danno verificati su un contatto Rapier.
- `cargo check -p engine_gameplay -p engine_editor`: superato.
- Il test conferma densità relative e modelli meccanici; non pretende di
  validare deformazione o rottura runtime.

## Lacune ancora aperte

- I profili sono preset del `MaterialLibrary`, ma non hanno ancora un pannello
  di calibrazione SI dedicato o preview di danno/frattura.
- La corrispondenza tra `MaterialKind` e `PhysicalSurfaceType` ora copre i
  preset core; i campi strutturali authorabili guidano l'analisi d'impatto,
  ma la soglia di snervamento non produce ancora deformazione geometrica e
  `physics.fracture` notifica la rottura senza generare frammenti da solo.
- Proprietà avanzate quali resistenza a trazione/taglio/flessione, umidità e
  usura non sono ancora implementate come parametri runtime.
- La matrice è estendibile con override via codice, ma non è ancora caricata da
  un catalogo di asset modificabile senza ricompilare.
- L'analisi impatti e il danno veicolo non sono ancora connessi a tutte le
  collisioni runtime di Metallari vs Truzzi. La sweep continua ora trasferisce
  an impulse based on reduced mass and relative speed to dynamic obstacles;
  new contacts damage body, engine and wheels, persist health on the entity
  component, display body health in the HUD, and reduce throttle/steering.
  Vehicle impacts now play a MetaSound selected from the contacted surface,
  with gain and pitch scaled by impact speed. Geometric deformation, localized
  component choice and unified audio for other collision paths remain open.
  Contact reports now also drive the Niagara surface table in PIE and the
  standalone runtime. Metal, wood, stone, glass, flesh, mud, snow and water have
  dedicated burst mappings; wood splinters, stone dust and glass fragments no
  longer reuse the metal sparks system. The report queue is capped at 128 events
  per frame drain. Automated tests verify the surface-to-system mapping and the
  Niagara controller simulation. The VFX table now resolves all 45 physical
  surface enum values to a family effect, while `Custom` deliberately produces
  no default effect. A recorded gameplay capture and visual review remain
  outstanding.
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
