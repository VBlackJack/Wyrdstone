[English version](README.md)

# Wyrdstone

**Wyrdstone** est un jeu Match-3 et de reconstruction de village nordique écrit en **Rust** avec **Bevy 0.15**, conçu pour **Windows**, **Android** et le **Web (WASM32 / WebGL2)**.

## Jouer dans le navigateur (PC & Smartphone)

Lancez le jeu directement sans installation sur ordinateur ou mobile (zone de jeu maximisée en Portrait et Paysage mobile y compris grands smartphones, mode plein écran Portrait ou Paysage avec synchronisation `visualViewport`, tiroirs Match-3 défilables sur smartphone, gestes tactiles, manifeste PWA et sauvegarde locale automatique dans `localStorage`) :

- **Version navigateur** : <https://vblackjack.github.io/Wyrdstone/>. Elle suit la branche `main` et peut donc être un peu en avance sur la dernière version publiée. La progression reste dans ce navigateur : effacer les données du site la supprime.

## Télécharger

- **Windows** : téléchargez `wyrdstone-vX.Y.Z-windows-x64.exe` depuis la [dernière version](https://github.com/VBlackJack/Wyrdstone/releases/latest) et lancez-le. Il n'y a rien à installer. Windows 64 bits.
- **Android** : installez `wyrdstone-vX.Y.Z-android-arm64.apk` depuis la même page. Android 8.0 ou plus récent, ARM 64 bits. Pour mettre à jour, installez le nouveau fichier par-dessus l'ancien : désinstaller efface votre progression.

Les changements sont dans les [notes de version](docs/fr/release-notes) et, en anglais, dans le [journal des modifications](CHANGELOG.md).

## Fonctionnalités

- **Match-3, Fureur Divine & Surcharge Ragnarok** : 6 runes nordiques élémentaires, Éclairs, Bombes de Surtr, Éclats du Bifrost (super-combos `Bifrost + Éclair/Bombe` avec aperçu en direct de l'explosion pendant le glissement), Plaques de glace, Chaînes de Fenrir, Caisses de givre, Reliques enfouies, Portails du Bifrost, Givre de Niflheim qui s'étend, **Brouillard de Niflheim**, **Runes Maudites** à compte à rebours, aperçu en direct de la zone des outils (souris et tactile), coup suivant mémorisé pendant la chute des runes, indices qui suivent vos objectifs, premiers pas guidés, **1 Annulation gratuite** (`Retour arrière`), **Animations Rapides (1,5x)**, navigation au clavier sur la grille (flèches + `Entrée`), HUD adaptatif à panneaux latéraux **DesktopWide** / **PhoneLandscape** et à tiroirs **Portrait**, cascade d'éclairs du **Bonus Valhalla** à la victoire, paliers d'**Aide de la Valkyrie** après une défaite, **badges daltonisme**, **Runes Favorites du Patron** (+50% de Fureur), **Fureur Divine** propre à chaque Dieu Patron (Thor, Freya, Loki, Odin) avec des **Autels de Dévotion à 5 paliers**, et **Surcharge Ragnarok** (score x2, +50% de dégâts aux Boss, immunité au givre).
- **Raids Boss, Gantelet du Ragnarok, Défi de la Semaine, Blitz de Valhalla, Mer calme, Survie & Épreuves** : Affrontez **Fenrir**, **Jormungandr**, **Surtr** et **Hel, Reine de Helheim** (combats en 2 phases avec **Étourdissement & Exposition**), tentez le **Gantelet du Ragnarok** contre les 4 Boss, à coups partagés et Fureur/Surcharge conservées, mesurez-vous au **Défi de la Semaine** déterministe pour les médailles Bronze/Argent/Or/Légende, sprintez en **Blitz de Valhalla** de 75 s (élan x1 à x8, gains de temps, médailles de Valkyrie), jouez le **Défi du Jour**, un nouveau plateau chaque jour avec des récompenses de série croissantes, voguez sur la **Mer calme** aux coups illimités et sans défaite, tenez bon en **Survie** avec les quelques coups que les cascades redonnent, ou résolvez les **6 Épreuves d'Yggdrasil** sans hasard, avec Sceaux d'or et redémarrage immédiat en 1 clic.
- **Le Grand Voyage** : Quittez le fjord pour une campagne de **neuf royaumes** (de Midgard à Asgard) et **54 étapes**, chaque royaume ayant sa carte peinte, ses formes de plateau, ses courts dialogues et **trois coffres à étoiles**. Des étapes de boss ferment plusieurs royaumes, et chaque étape peut être rejouée pour gagner plus d'étoiles.
- **Expédition 2.0, boucles de progression & Fjord Vivant** : Enchaînez les **Expéditions** roguelite avec **6 Reliques d'Expédition**, **3 Serments du Scalde**, 6 schémas de plateau en rotation et un **Boss toutes les 5 vagues** ; entretenez la **Flamme du Valhalla**, utilisez le **Dernier Souffle**, récoltez le **Grenier Hors-Ligne**, suivez la carte **Prochain objectif** qui mène à la récompense ou à l'amélioration la plus proche, remplissez les **Contrats du Jour** sur le **Sentier du Skalde cyclique** et infini (+15% de récompenses par cycle jusqu'à +150%, XP excédentaire conservée), montez 6 bâtiments jusqu'à la **Maîtrise 5 étoiles** avec **Doubles Amulettes** et **5 Synergies Divines**, brassez des **Breuvages de Guerre**, accomplissez 12 Exploits du Scalde et 18 quêtes de la Saga, puis les **Décrets sans fin du Jarl** (outil bonus tous les 5 décrets), rechargez en boucle les **5 Collections**, érigez la **Merveille d'Yggdrasil en 10 stades** (+butin, récoltes et dégâts aux Boss), relancez le village dans l'**Ascension des Neuf Mondes**, qui traverse cinq royaumes tour à tour (Midgard, Jotunheim, Nidavellir, Vanaheim, Asgard), chacun avec son atmosphère, en conservant les déblocages permanents, et exportez/importez des sauvegardes JSON (un fichier sur Windows et Android, une copie gardée dans le même navigateur sur le Web).

## Commandes

- **Souris et tactile** : faites glisser une rune vers sa voisine, ou touchez une rune puis celle d'à côté.
- **Sur le plateau** : flèches et `Entrée` pour choisir et échanger, `Espace` ou `F` pour la Fureur Divine, `1` à `6` pour les outils, `H` pour un indice, `Retour arrière` pour annuler, `Échap` pour le menu de pause.
- **Au village** : `1` à `6` ou `Tab` pour ouvrir un bâtiment, puis `Entrée` pour jouer son niveau, `C` pour tout récolter, `Q` pour la quête (touche `A` sur un clavier AZERTY), `E` pour les modes de jeu, `G` pour le clan, `F1` pour le guide.
- **Sur la carte du Grand Voyage** : balayez l'écran ou utilisez les flèches gauche et droite pour changer de royaume, `Entrée` pour ouvrir la prochaine étape quand son royaume est affiché.
- **Partout** : `M` coupe le son (touche `,` sur un clavier AZERTY) et `Échap` revient en arrière, comme le bouton Retour d'Android. Sur Windows, `F11` passe en plein écran.

## Votre progression

- **Windows** : `%LOCALAPPDATA%\julienbombled\Wyrdstone\data\wyrdstone_save.json`, avec la sauvegarde précédente à côté dans `wyrdstone_save.json.bak`.
- **Android** : dans le stockage privé de l'application. Désinstaller le jeu l'efface.
- **Navigateur** : dans le `localStorage` du site. Effacer les données du site la supprime. Jouez dans un seul onglet à la fois : dès qu'un autre onglet a enregistré, l'onglet resté ouvert n'enregistre plus et demande de recharger la page. Une sauvegarde que le jeu ne peut pas lire, ou une sauvegarde d'une version plus récente remplacée par "Nouvelle Saga" ou "Importer sauvegarde", est d'abord copiée sous la clé `wyrdstone_save_copies`, une liste JSON des trois derniers textes, du plus ancien au plus récent.

"Exporter sauvegarde" écrit `wyrdstone_backup.json` à côté de la sauvegarde sur Windows, et dans le dossier de fichiers externes de l'application sur Android. Désinstaller le jeu efface aussi ce dossier : copiez d'abord le fichier sur un ordinateur si vous voulez le garder. Dans un navigateur, la copie reste dans le même navigateur, et effacer les données du site la supprime aussi.

## Architecture

- `crates/wyrdstone_core` : logique pure en Rust (campagne du Grand Voyage, plateau Match-3, gravité, portails, givre rampant, cascades, boosters, Dieux Patrons, Surcharge Ragnarok, Raids Boss, Gantelet, Blitz de Valhalla, Mer calme, Survie, Épreuves d'Yggdrasil, Expédition 2.0, Sentier du Skalde cyclique, Décrets sans fin, Merveille d'Yggdrasil, Ascension des Neuf Mondes, Doubles Amulettes & Synergies, i18n EN/FR, sauvegarde JSON atomique).
- `crates/wyrdstone_game` : couche graphique Bevy 2D avec une carte du fjord et des illustrations nordiques peintes, modules `city_ui/` et `match3_scene/`, défilement molette + tactile, audio WAV procédural (avec BGM dédiée Boss Raid), contrôles souris et tactile, intégration Android `NativeActivity` (`cargo-apk`), et cible Web WASM32 WebGL2 avec persistance `localStorage`.
- `web/` : enveloppe navigateur auto-localisée FR/EN (`web/index.html`) et manifeste PWA (`web/manifest.webmanifest`) adaptés aux écrans PC larges et smartphones avec plein écran Portrait/Paysage, synchronisation `visualViewport` / `:fullscreen`, zones sûres et verrouillage du scroll tactile.
- `assets/locales/` : fichiers de traduction anglais (`en.json`) et français (`fr.json`).
- `assets/data/` : données de jeu externalisées au format RON (`balance.ron`, `buildings.ron`, `levels.ron`, `quests.ron`, `amulets.ron`, `collections.ron`, `tool_shop.ron`, `bosses.ron`, `achievements.ron`, `trials.ron`, `voyage.ron`).
- `assets/sprites/`, `assets/fonts/` : illustrations et polices, intégrées au jeu. Les polices (Cinzel Decorative, Inter) sont sous licence SIL Open Font License 1.1.
- `android/res/` : icône de lancement Android.
- `docs/release-notes/`, `docs/fr/release-notes/` : notes de version en anglais et en français.

## Compilation et lancement (PowerShell)

Prérequis : Rust 1.97.1, la version utilisée par la CI (les plus anciennes ne sont pas testées), et sous Windows les outils de compilation C++ de Visual Studio avec le SDK Windows.

### Contrôles

Ces contrôles tournent sur chaque pull request :

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

### Windows

```powershell
cargo run --bin wyrdstone
```

### Outils de développement

```powershell
cargo run --release -p wyrdstone_core --example balance_report
cargo run -p wyrdstone_game --bin wyrdstone --features dev-capture
```

La première commande affiche les taux de victoire de joueurs simulés. La seconde écrit une image de chaque écran dans `local/captures`, sans lire ni modifier votre sauvegarde.

Pour jouer sur le vrai plateau avec des doigts simulés, dans une fenêtre cachée, aux tailles et densités d'écran d'un téléphone (environ cinq minutes, une ligne `PLAY PASS` ou `PLAY FAIL` par vérification) :

```powershell
$env:WYRDSTONE_CAPTURE_PLAY = "1"
cargo run -p wyrdstone_game --bin wyrdstone --features dev-capture
Remove-Item Env:WYRDSTONE_CAPTURE_PLAY
```

### Web (WASM32 / Navigateur)

Prérequis : cible Rust `wasm32-unknown-unknown` et `wasm-bindgen-cli` dans la version exacte de `wasm-bindgen` inscrite dans `Cargo.lock` (0.2.130 aujourd'hui).

```powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo build --profile wasm-release --locked --target wasm32-unknown-unknown --bin wyrdstone
wasm-bindgen --out-dir dist --out-name wyrdstone --target web --no-typescript target/wasm32-unknown-unknown/wasm-release/wyrdstone.wasm
Copy-Item web/index.html dist/index.html
Copy-Item web/manifest.webmanifest dist/manifest.webmanifest
Copy-Item -Recurse -Force web/icons dist/
```

Servez `dist/` via un serveur HTTP local (par exemple `python -m http.server -d dist 8080`) et ouvrez `http://localhost:8080`. Le déploiement continu vers GitHub Pages est assuré par `.github/workflows/pages.yml` à chaque push sur `main`.

### Android (APK ARM64)

Prérequis : Android SDK avec la plateforme 35 et les build-tools 35.0.0, NDK 27.2.12479018, un JDK, les variables d'environnement `ANDROID_HOME` et `ANDROID_NDK_HOME`, la cible Rust `aarch64-linux-android` et `cargo-apk`.

```powershell
rustup target add aarch64-linux-android
cargo install cargo-apk --version 0.10.0 --locked
cargo apk build -p wyrdstone_game --lib
```

L'APK est écrit dans `target/debug/apk/wyrdstone_game.apk`. Une compilation de release (`--release`) demande un keystore de signature, décrit dans la section suivante.

### Signature de release (Android)

Le workflow de release signe l'APK avec un keystore stocké dans deux secrets du dépôt GitHub :

- `ANDROID_KEYSTORE_BASE64` : le fichier keystore, encodé en base64.
- `ANDROID_KEYSTORE_PASSWORD` : le mot de passe du keystore.

Créer le keystore une seule fois et le conserver précieusement (le perdre empêche de mettre à jour les applications installées) :

```powershell
keytool -genkeypair -v -keystore release.keystore -alias wyrdstone -keyalg RSA -keysize 2048 -validity 10000
[Convert]::ToBase64String([IO.File]::ReadAllBytes("release.keystore")) | Set-Clipboard
```

Coller le contenu du presse-papiers dans `ANDROID_KEYSTORE_BASE64`. Le job échoue avec un message clair si l'un des secrets est absent. En local, définir `CARGO_APK_RELEASE_KEYSTORE` et `CARGO_APK_RELEASE_KEYSTORE_PASSWORD` avant `cargo apk build -p wyrdstone_game --lib --release`.

## Licence

Copyright 2026 Julien Bombled - Sous licence [Apache License 2.0](LICENSE).
