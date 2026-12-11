# DragonGeometry — Guida editor

1. Importare una mesh statica opaca nel normale Content Browser. Aprirla nello **Static Mesh Editor**.
2. Dal menu **DragonGeometry** scegliere 32, 64 o 128 triangoli per foglia. Il controllo modifica il metadata della mesh nel registro e invalida la copia Vulkan; **Use traditional geometry** lo rimuove. Il tooltip di rifiuto indica le primitive deformabili, trasparenti o troppo piccole.
3. **Cook .emesh** scrive il formato con pagine indice se presente il metadata. Usare **Spawn in Level** per vedere la mesh nel viewport normale. L'anteprima del documento mostra il preset, non una mappa di residency.

Il percorso CLI può creare una scena standalone a partire da un glTF/GLB reale; vedere [comandi](MANDATO_37_HANDOFF.md). `RDE_DRAGON_GEOMETRY=0` disabilita la gerarchia nel renderer mantenendo lo stesso asset cooked. I log di cattura standalone distinguono nodi visitati, draw e triangoli sottomessi da questo percorso. Il workflow interattivo editor/PIE non è ancora qualificato; controlli per streaming, errore proiettato e budget non sono esposti.
