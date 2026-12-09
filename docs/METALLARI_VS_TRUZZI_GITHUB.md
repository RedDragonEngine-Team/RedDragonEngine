# Metallari vs Truzzi su GitHub

Il progetto si trova nel repository privato [marcocostanza/MetallariVsTruzzi](https://github.com/marcocostanza/MetallariVsTruzzi). RedDragonEngine si trova nel repository [RedDragonEngine-Team/RedDragonEngine](https://github.com/RedDragonEngine-Team/RedDragonEngine).

Il repository del gioco contiene scene, materiali, texture, modelli, animazioni, audio, blueprint e dati del progetto. Alcune risorse dei personaggi si trovano nella cartella `assets/characters/` del repository dell'engine. I due repository vanno quindi usati insieme.

## Chi può scaricarlo

Il repository del gioco è **privato**. Il proprietario e gli account GitHub a cui il proprietario concede accesso possono clonarlo. L'accesso a RedDragonEngine o l'appartenenza al team dell'engine non concede automaticamente accesso al repository personale del gioco.

Michele può scaricarlo dopo che Marco ha invitato il suo account GitHub come collaboratore e Michele ha accettato l'invito. Alla verifica del 9 dicembre 2026 risultava collaboratore soltanto `marcocostanza`; l'account GitHub di Michele non è stato identificato, quindi non è stato inviato alcun invito. Le autorizzazioni possono cambiare.

Per invitare Michele, Marco può aprire il repository del gioco su GitHub, andare in **Settings → Collaborators**, scegliere **Add people** e cercare il suo nome utente GitHub. Michele deve accettare l'invito ricevuto. Un accesso con permesso di scrittura gli consente anche di pubblicare le proprie modifiche.

## Installazione su un altro PC Windows

Occorrono Git, Rust con toolchain MSVC, Visual Studio Build Tools con gli strumenti C++ e un driver Vulkan. Prima del clone, accedere a GitHub con un account autorizzato al repository privato.

```powershell
git clone https://github.com/RedDragonEngine-Team/RedDragonEngine.git
Set-Location RedDragonEngine
Move-Item -LiteralPath 'projects/MetallariVsTruzzi' -Destination 'MetallariVsTruzzi.engine-stub'
git clone https://github.com/marcocostanza/MetallariVsTruzzi.git 'projects/MetallariVsTruzzi'
cargo run --release -p engine_editor --bin engine-editor -- --project 'projects/MetallariVsTruzzi/MetallariVsTruzzi.eproj.json'
```

Il primo snapshot del gioco è stato pubblicato insieme all'engine al commit `8da573f9c2ab826bc814a8033d0ca5c87bc3d79c`. La cartella iniziale del clone engine contiene due file tracciati del progetto: il comando `Move-Item` li conserva prima di clonare il repository completo.

## Aggiornamenti

I repository hanno cronologie separate. Dalla radice dell'engine, `git pull --ff-only` aggiorna il codice dell'engine e `git -C projects/MetallariVsTruzzi pull --ff-only` aggiorna il gioco. Per pubblicare le modifiche, eseguire `git add`, `git commit` e `git push` nel repository che contiene i file modificati.

Cache DDC, autosalvataggi e stato locale dell'editor non sono inclusi nel repository del gioco. Le condizioni e la provenienza delle risorse sono documentate nel file `Content/Data/ATTRIBUTION.txt` del progetto.
