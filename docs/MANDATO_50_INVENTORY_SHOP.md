# MANDATO 50 — INVENTORY, MERCHANT SHOP & NOTIFICATIONS (`WS64–WS66`)

## 1. Inventory & Equipment Canonici (`WS64`)
Consolida `engine_gameplay::items_inventory` (`ItemDefinition`, `ItemInstance`, stack/split, politiche `SlotLimited` / `Grid2D` / `WeightLimited` / `Combined`, durabilità, rarità/tag metadata, `EquipmentComponent` con `SocketAttachmentSpec` su ossa scheletriche, quest item protection, confronto statistiche e drag-and-drop validato da `DragonUI`).

## 2. Merchant Shop, Servizi, Upgrade & Repair (`WS65`)
`ShopDefinition` (`crates/engine_gameplay/src/dragon_rpg_systems.rs`) implementa transazioni atomiche validate nel Gameplay Framework sopra `economy::Wallet` e `InventoryContainer`:
- **Buy / Sell Atomici**: verifica apertura negozio, `access_condition`, reputazione minima, sconti dinamici basati sulla reputazione (`effective_buy_price`), stock limitato + timer di `restock` e blocco vendita dei `quest_item`. Se l'inventario è pieno, il portafoglio e lo stock restano intatti.
- **Servizi NPC**: `repair_item_instance` (ripristino durabilità) e `upgrade_item_instance` (avanzamento `upgrade_tier`), oltre a `CraftingRecipeDef`.

## 3. Notification Center (`WS66`)
`GameplayNotificationCenter` gestisce tutte le 12 categorie di feedback gameplay con coda ordinata per priorità, durata, deduplicazione e raggruppamento (`grouped_count`, es. `x2`, `x3`), trigger audio e binding diretto ai toast `DragonUI`.
