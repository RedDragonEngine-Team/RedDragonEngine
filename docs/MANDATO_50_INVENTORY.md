# MANDATO 50 — INVENTORY, EQUIPMENT & MERCHANT SHOP FRAMEWORK (`WS64–WS66`)

## 1. Inventario ed Equipaggiamento Canonici (`crates/engine_gameplay/src/items_inventory.rs`)
Il sistema inventario canonico è condiviso tra runtime gameplay, `DragonUI` MVVM e salvataggi `UnifiedM50SavePayload`:
- **Politiche contenitore (`InventoryPolicy`)**: `SlotLimited`, `WeightLimited`, `Grid2D` e `Combined`.
- **Operazioni atomiche**: inserimento con auto-stacking fino a `max_stack`, divisione stack (`split`), ordinamento, filtri per categoria/tag, durabilità, `upgrade_tier` e protezione `quest_item` (impossibili da scartare o vendere accidentalmente).
- **Equipaggiamento & Socket Scheletrici (`EquipmentComponent`)**: slot tipizzati (`MainHand`, `OffHand`, `Head`, `Chest`, `Accessory`, `ConsumableQuick`) con `SocketAttachmentSpec` collegato alle ossa del rig (`Hand_R` per la chitarra Explorer `wpn_explorer_guitar`) e ricalcolo immediato dei modificatori `AttributeSet` GAS.
- **Drag & Drop Tipizzato `DragonUI` (`WS16`)**: `TypedDragPayload::InventoryItem` valida slot sorgente/destinazione ed emette `UiCommand::MoveInventorySlot` / `EquipInventoryItem` senza mutare direttamente l'albero UI durante il traversal.

## 2. Negozi Mercante, Riparazione e Potenziamento (`crates/engine_gameplay/src/dragon_rpg_systems.rs`)
`ShopDefinition` (`Content/Data/shops.json`) governa l'economia NPC sopra `Wallet` e `InventoryContainer`:
- **Acquisto e Vendita Transazionali (`buy_from_shop`, `sell_to_shop`)**: verificano apertura negozio (`open`), `access_condition`, reputazione fazione minima, calcolo sconto dinamico per reputazione (`effective_buy_price`), disponibilità `stock` e capienza inventario prima di addebitare valuta. In caso di inventario pieno la transazione fallisce in modo atomico (`Err`) senza perdita di crediti o stock.
- **Restock & Servizi**: timer automatico `restock_interval_s`, servizio riparazione (`repair_item_instance`) e potenziamento (`upgrade_item_instance`).
- Validato nel negozio di **Vincenzo (`shop_vincenzo_noce`)** in Piazza Noce (`WBP_MerchantShop.ui.json`).

## 3. Notification Center (`GameplayNotificationCenter`, `WS66`)
Coda prioritaria con deduplicazione automatica (`grouped_count`, es. `Corde Rinforzate x3`), durata configurabile per severità e binding diretto ai toast animati in `WBP_ActionHUD.ui.json`.
