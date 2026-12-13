# MANDATO 51-P — Explorer Guitar Weapon Attachment Report

## Causa del bug precedente e correzione strutturale (`engine_runtime/src/main.rs`)
Nel Mandato 51, `Protagonist_ElectricGuitar` risultava ancora fissa a `[0.85, 0.52, 2.15]` nonostante il `WeaponSocket` ne aggiornasse il transform, perché `sync_runtime_scene_colliders` aveva creato un rigid body statico Rapier che `self.physics.step` riscriveva sul transform ogni frame.
- **Fix generico:** quando `WeaponSocket` aggancia un'entità arma, rimuove automaticamente il body fisico statico (`self.physics.remove_body(wid)`), applica l'offset in spazio metri (immune allo scala `0.01` dell'Armature Mixamo/Meshy) e commuta dinamicamente tra `holster_bone` (`mixamorig:Spine2`) e `hand_bone` (`mixamorig:RightHand`).

## Configurazione data-driven (`Content/Data/weapon_socket.json`)
- **Sulla schiena (esplorazione/idle/corsa):** `holster_bone: "Spine2"`, `holster_offset: [0.02, -0.08, -0.22]`, `holster_euler_deg: [0.0, 180.0, 32.0]`, `scale: 0.92`.
  - Verificato in `shots/02_rear.png` e `shots/01_front.png`: chitarra Explorer posizionata in diagonale sulla schiena, nessuna chitarra duplicata o sospesa a terra.
- **In mano (attacchi/combattimento):** `hand_bone: "RightHand"`, `hand_offset: [0.0, 0.04, 0.14]`, `hand_euler_deg: [85.0, 15.0, -25.0]`.
  - Verificato in `shots/12_guitar_hand.png`: impugnatura coerente durante `anim.combat.guitar_sweep` tenendo conto dell'assenza di ossa dita sul rig 24-ossa Meshy.
