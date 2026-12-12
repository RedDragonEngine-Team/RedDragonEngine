# Test M47

Il log workspace_final.log riporta 793 test superati, 0 falliti, 31 ignorati con cargo test --workspace --lib --bins --tests --no-fail-fast. Due warning dell’editor. Il sottoinsieme engine_render in aotest.log comprende 134 test superati e 31 ignorati. Sono presenti test del filtro triangoli, proiezione delle pagine, parametro Abbe e compilazione degli entry point SPIR-V. I test ignorati non entrano nei successi.

La prima serie lightsN ha rilevato una decorazione ArrayStride non valida. Le ripetizioni clusterN dopo la correzione hanno restituito [0,0,0]. Anche vsm, fixed, validated_rt, validated_raster, progressive, compact_ctrl, ao, hybrid, hybrid_control, city1024, city8192 e xess hanno contatori nulli in senso numerico. Un campo validation JSON null indica invece assenza delle layer. Il primo tentativo ddgi_vvl non le aveva caricate ed è escluso.

Verifica GPU con VK_LAYER_PATH limitato al processo. Nessuna certificazione di GPU-assisted validation, perdita dispositivo o memory leak a lungo termine. Le immagini e i log grezzi restano fuori dal repository.
