# M48 · Verifica della base e isolamento

Il 12 dicembre 2026 la copia C:/Users/Marco/RedDragonEngine era su main locale a 77d87dea98d92bf7540d973c1afb835c97c9545b. La copia M39 era detached allo stesso commit. Il worktree D:/RedDragonEngine-M42 era su feature/mandato-48-global-illumination-production a 2d4e0809c731a63c66e7a5c9d1814061e94813dd. Ho creato m48-def in questo worktree.

Il riferimento origin/main e la lettura diretta di refs/heads/main con git ls-remote concordavano con M48-C. Il reflog locale di origin/main mostra il passaggio da 77d87de a 2d4e080 tramite push. Il test di ascendenza di main ha restituito zero. I 22 commit in più comprendono 4c0306b (A), 33c3837 (B) e 2d4e080 (C). È verificata la pubblicazione nella storia di main, senza prova di tre push separati. La storia visibile conserva la base locale. Queste verifiche non ricostruiscono eventuali modifiche mai registrate di terzi.

Cinque file modificati prima della sessione includevano scene e confronti HDR, metriche, AOV del Path Tracer e correzioni dell’attenuazione legacy nei due shader RTX e ReSTIR. Sono confluiti in cf77d25 insieme alle correzioni di trasporto. La baseline def_base include già quelle modifiche locali. Il binario preesistente ha saltato il piano analitico, quindi def_before è escluso dai confronti. Nessun reset, merge, rebase o push. Lasciati fuori dai commit docs/docs48.rar su D e svgf_reprojection.wgsl nella copia C. Nessuna modifica agli asset, a Gameplay Creation Suite o a MetallariVsTruzzi.

Cache Cargo D:/rde-m42-target ed evidenze D:/rde-m48-evidence. All’avvio D aveva circa 316 GiB disponibili.
