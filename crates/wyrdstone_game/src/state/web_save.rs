/*
 * Copyright 2026 Julien Bombled
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

//! The browser save. Every open tab shares `localStorage`, so each page remembers the texts it
//! last read or wrote and never replaces a save that changed since.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bevy::prelude::*;
use wyrdstone_core::SaveData;

use super::{
    has_saved_progress, now_unix_secs, GameContext, ReadOnlyCause, NOTICE_BACKUP_OTHER_TAB,
    NOTICE_SAVE_NEWER_VERSION, NOTICE_SAVE_OTHER_TAB, NOTICE_SAVE_READ_ONLY,
};

/// Primary save key in browser `localStorage`.
const WEB_STORAGE_SAVE_KEY: &str = "wyrdstone_save_v5";
/// Backup save key in browser `localStorage`.
const WEB_STORAGE_BACKUP_KEY: &str = "wyrdstone_backup_v5";
/// Notice shown when the backup cannot be written or read.
const NOTICE_BACKUP_ERROR: &str = "city.panel.backup.error";

/// The browser storage the page shares with the other tabs.
#[cfg(target_arch = "wasm32")]
#[derive(Clone)]
pub(super) struct PageStorage(web_sys::Storage);

#[cfg(target_arch = "wasm32")]
impl PageStorage {
    /// `None` when the browser gives no access to `localStorage`.
    pub(super) fn open() -> Option<Self> {
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .map(Self)
    }

    pub(super) fn read(&self, key: &str) -> Result<Option<String>, String> {
        self.0
            .get_item(key)
            .map_err(|_| "Failed to read browser localStorage".to_string())
    }

    pub(super) fn write(&self, key: &str, value: &str) -> Result<(), String> {
        self.0
            .set_item(key, value)
            .map_err(|_| "Failed to write save to browser localStorage".to_string())
    }
}

/// In-memory stand-in for the browser storage, shared by its clones.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Default)]
pub(super) struct PageStorage(Arc<Mutex<MemoryStore>>);

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct MemoryStore {
    items: HashMap<String, String>,
    fail_reads: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl PageStorage {
    fn store(&self) -> MutexGuard<'_, MemoryStore> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn read(&self, key: &str) -> Result<Option<String>, String> {
        let store = self.store();
        if store.fail_reads {
            return Err("read failure".to_string());
        }
        Ok(store.items.get(key).cloned())
    }

    pub(super) fn write(&self, key: &str, value: &str) -> Result<(), String> {
        self.store()
            .items
            .insert(key.to_string(), value.to_string());
        Ok(())
    }

    /// Makes every read fail, or work again.
    fn set_fail_reads(&self, fail: bool) {
        self.store().fail_reads = fail;
    }

    /// Empties the storage, as a player clearing the site data does.
    fn clear(&self) {
        self.store().items.clear();
    }
}

/// What this page knows of the browser storage.
#[derive(Clone, Default)]
pub(super) struct WebSave {
    /// The save text this page last read or wrote.
    seen_save: Option<String>,
    /// The backup text this page last read or wrote.
    seen_backup: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    storage: Option<PageStorage>,
}

/// What the page found in the browser storage when it opened.
#[derive(Default)]
pub(super) struct WebLoad {
    /// The save to start from: the primary one, or else the backup.
    pub(super) saved: Option<SaveData>,
    pub(super) save_file_verified: bool,
    pub(super) save_read_only: bool,
    pub(super) save_read_only_cause: Option<ReadOnlyCause>,
    pub(super) save_read_only_has_progress: bool,
    pub(super) status_notice_key: Option<String>,
    pub(super) has_unreadable_save: bool,
    pub(super) web: WebSave,
}

/// True when something is stored which is not what the page last read or wrote. An empty
/// storage is never a conflict: nothing can be overwritten.
fn changed_elsewhere(last_seen: Option<&str>, stored: Option<&str>) -> bool {
    stored.is_some_and(|stored| last_seen != Some(stored))
}

/// Reads the save as the page opens. The raw texts are kept whether or not they parse, so an
/// unreadable save does not lock the page at every reload.
pub(super) fn load(storage: &PageStorage) -> WebLoad {
    let raw_save = storage.read(WEB_STORAGE_SAVE_KEY).ok().flatten();
    let raw_backup = storage.read(WEB_STORAGE_BACKUP_KEY).ok().flatten();
    let mut load = WebLoad {
        web: WebSave {
            seen_save: raw_save.clone(),
            seen_backup: raw_backup.clone(),
            #[cfg(not(target_arch = "wasm32"))]
            storage: Some(storage.clone()),
        },
        ..default()
    };
    let backup = || {
        raw_backup
            .as_deref()
            .and_then(|raw| SaveData::from_json_validated(raw).ok())
    };
    if let Some(raw) = raw_save.as_deref() {
        match SaveData::from_json_validated(raw) {
            Ok(saved) => {
                load.save_file_verified = true;
                load.saved = Some(saved);
                return load;
            }
            Err(err) => {
                load.has_unreadable_save = true;
                if err.contains("newer version") {
                    warn!("Wyrdstone web save was written by a newer version: {err}");
                    load.save_read_only = true;
                    load.save_read_only_cause = Some(ReadOnlyCause::NewerVersion);
                    load.status_notice_key = Some(NOTICE_SAVE_NEWER_VERSION.to_string());
                    load.saved = backup();
                    load.save_read_only_has_progress = load.saved.is_some();
                    return load;
                }
                warn!("Wyrdstone web save could not be parsed: {err}");
            }
        }
    }
    load.saved = backup();
    load
}

impl GameContext {
    /// The storage to save into, `None` when there is none.
    pub(super) fn page_storage(&self) -> Option<PageStorage> {
        #[cfg(target_arch = "wasm32")]
        {
            // Opened each time: the browser handle cannot be kept in a resource.
            PageStorage::open()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.web.storage.clone()
        }
    }

    /// Looks for a save written by another page since this one last read or wrote it, and makes
    /// the session read-only when there is one.
    fn find_save_changed_elsewhere(&mut self, storage: &PageStorage) -> Result<bool, String> {
        let stored = storage.read(WEB_STORAGE_SAVE_KEY)?;
        if !changed_elsewhere(self.web.seen_save.as_deref(), stored.as_deref()) {
            return Ok(false);
        }
        // The progress of this tab may still be exported. A session already read-only keeps
        // what it knew.
        if !self.save_read_only {
            self.save_read_only_has_progress = true;
        }
        self.save_read_only = true;
        self.save_read_only_cause = Some(ReadOnlyCause::OtherTab);
        self.status_notice_key = Some(NOTICE_SAVE_OTHER_TAB.to_string());
        Ok(true)
    }

    /// Writes the save, unless the session is read-only or another page changed it. A failed
    /// read refuses this write only.
    pub(super) fn write_web_save(&mut self, storage: &PageStorage) -> Result<(), String> {
        if self.save_read_only {
            self.status_notice_key = self.save_read_only_notice().map(str::to_string);
            return Err("web save is read-only".to_string());
        }
        if self.find_save_changed_elsewhere(storage)? {
            return Err("web save was changed by another page".to_string());
        }
        let json = self
            .build_save_snapshot()
            .to_json()
            .map_err(|e| format!("Failed to serialize web save: {e}"))?;
        storage.write(WEB_STORAGE_SAVE_KEY, &json)?;
        self.web.seen_save = Some(json);
        self.save_file_verified = true;
        if has_saved_progress(&self.city, self.tutorial_step) {
            self.has_existing_save = true;
        }
        Ok(())
    }

    /// Allows New Saga and Import only while no other page changed the save.
    pub(super) fn check_web_replace(&mut self, storage: &PageStorage) -> Result<(), &'static str> {
        match self.find_save_changed_elsewhere(storage) {
            Ok(false) => Ok(()),
            Ok(true) => Err(NOTICE_SAVE_OTHER_TAB),
            Err(err) => {
                error!("Wyrdstone web save could not be checked before replacing it: {err}");
                self.status_notice_key = Some(NOTICE_SAVE_READ_ONLY.to_string());
                Err(NOTICE_SAVE_READ_ONLY)
            }
        }
    }

    /// Writes the backup, unless another page changed it: the stored one is then kept.
    pub(super) fn export_web_backup(
        &mut self,
        storage: &PageStorage,
    ) -> Result<String, &'static str> {
        let stored = storage.read(WEB_STORAGE_BACKUP_KEY).map_err(|e| {
            warn!("Wyrdstone backup export failed: {e}");
            NOTICE_BACKUP_ERROR
        })?;
        if changed_elsewhere(self.web.seen_backup.as_deref(), stored.as_deref()) {
            return Err(NOTICE_BACKUP_OTHER_TAB);
        }
        let json = self.build_save_snapshot().to_json().map_err(|e| {
            warn!("Wyrdstone backup serialize failed: {e}");
            NOTICE_BACKUP_ERROR
        })?;
        storage.write(WEB_STORAGE_BACKUP_KEY, &json).map_err(|e| {
            warn!("Wyrdstone backup export failed: {e}");
            NOTICE_BACKUP_ERROR
        })?;
        self.web.seen_backup = Some(json);
        Ok(format!("localStorage:{WEB_STORAGE_BACKUP_KEY}"))
    }

    /// Imports the backup. Only a finished import counts as having seen it: a refused one must
    /// not let this page replace the backup of another.
    pub(super) fn import_web_backup(&mut self, storage: &PageStorage) -> Result<(), &'static str> {
        let raw = match storage.read(WEB_STORAGE_BACKUP_KEY) {
            Ok(Some(raw)) => raw,
            Ok(None) => return Err("city.panel.backup.missing"),
            Err(e) => {
                warn!("Wyrdstone backup import failed: {e}");
                return Err(NOTICE_BACKUP_ERROR);
            }
        };
        let saved = SaveData::from_json_validated(&raw).map_err(|e| {
            warn!("Wyrdstone backup import failed: {e}");
            NOTICE_BACKUP_ERROR
        })?;
        self.apply_imported_save(saved)?;
        self.web.seen_backup = Some(raw);
        Ok(())
    }
}

/// Looks at the browser save once per second of wall clock, so also on the first frame after
/// the page comes back. A stale tab must tell the player before a board is played for nothing,
/// not at the next write.
pub fn watch_web_save(mut ctx: ResMut<GameContext>, mut last_look: Local<u64>) {
    let now = now_unix_secs();
    if now == *last_look {
        return;
    }
    *last_look = now;
    if ctx.save_read_only {
        return;
    }
    let Some(storage) = ctx.page_storage() else {
        return;
    };
    // A failed read is left to the next write, which reports it.
    let found = ctx
        .bypass_change_detection()
        .find_save_changed_elsewhere(&storage);
    if matches!(found, Ok(true)) {
        ctx.set_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::watch_web_save;
    use wyrdstone_core::save::SAVE_SCHEMA_VERSION;

    const NOTICE_BACKUP_READ_ONLY: &str = "city.panel.backup.read_only";

    /// A page opened on the storage, as `initialize` does in the browser.
    fn open_tab(storage: &PageStorage) -> GameContext {
        let mut ctx = GameContext::for_tests();
        let load = load(storage);
        if let Some(saved) = load.saved {
            ctx.city = saved.city;
        }
        ctx.save_file_verified = load.save_file_verified;
        ctx.save_read_only = load.save_read_only;
        ctx.save_read_only_cause = load.save_read_only_cause;
        ctx.save_read_only_has_progress = load.save_read_only_has_progress;
        ctx.status_notice_key = load.status_notice_key;
        ctx.web = load.web;
        ctx
    }

    /// A storage which already holds a save.
    fn saved_storage() -> PageStorage {
        let storage = PageStorage::default();
        open_tab(&storage).persist();
        assert!(stored_save(&storage).is_some());
        storage
    }

    fn stored_save(storage: &PageStorage) -> Option<String> {
        storage.read(WEB_STORAGE_SAVE_KEY).expect("storage reads")
    }

    fn stored_backup(storage: &PageStorage) -> Option<String> {
        storage.read(WEB_STORAGE_BACKUP_KEY).expect("storage reads")
    }

    fn newer_save() -> String {
        format!(r#"{{"schema_version":{}}}"#, SAVE_SCHEMA_VERSION + 1)
    }

    fn gain_wood(ctx: &mut GameContext, wood: u32) {
        ctx.city.resources.wood += wood;
    }

    fn assert_stale(ctx: &GameContext) {
        assert!(ctx.save_read_only);
        assert_eq!(ctx.save_read_only_cause, Some(ReadOnlyCause::OtherTab));
        assert_eq!(ctx.save_read_only_notice(), Some(NOTICE_SAVE_OTHER_TAB));
    }

    #[test]
    fn only_a_stored_text_the_page_has_not_seen_is_a_change() {
        let newer = newer_save();
        assert!(!changed_elsewhere(None, None));
        assert!(!changed_elsewhere(Some("a"), None));
        assert!(!changed_elsewhere(Some("a"), Some("a")));
        assert!(changed_elsewhere(None, Some("a")));
        assert!(changed_elsewhere(Some("a"), Some("b")));
        assert!(changed_elsewhere(Some("a"), Some(&newer)));
    }

    #[test]
    fn an_older_tab_never_overwrites_a_newer_one() {
        let storage = saved_storage();
        let mut older = open_tab(&storage);
        let mut newer = open_tab(&storage);
        gain_wood(&mut newer, 7);
        newer.persist();
        let kept = stored_save(&storage);

        older.persist();

        assert_eq!(stored_save(&storage), kept);
        assert_stale(&older);
        assert_eq!(
            older.status_notice_key.as_deref(),
            Some(NOTICE_SAVE_OTHER_TAB)
        );
        gain_wood(&mut older, 1);
        older.persist();
        assert_eq!(stored_save(&storage), kept);
    }

    #[test]
    fn a_single_tab_keeps_saving() {
        let storage = saved_storage();
        let mut ctx = open_tab(&storage);
        for _ in 0..3 {
            gain_wood(&mut ctx, 5);
            let before = stored_save(&storage);
            ctx.persist();
            assert_ne!(stored_save(&storage), before);
            assert!(!ctx.save_read_only);
        }
    }

    #[test]
    fn the_second_tab_to_write_on_an_empty_storage_is_refused() {
        let storage = PageStorage::default();
        let mut first = open_tab(&storage);
        let mut second = open_tab(&storage);
        first.persist();
        let kept = stored_save(&storage);
        gain_wood(&mut second, 3);

        second.persist();

        assert_eq!(stored_save(&storage), kept);
        assert_stale(&second);
    }

    #[test]
    fn a_save_from_a_newer_game_stored_by_another_tab_is_left_alone() {
        let storage = saved_storage();
        let mut ctx = open_tab(&storage);
        storage
            .write(WEB_STORAGE_SAVE_KEY, &newer_save())
            .expect("write");

        ctx.persist();

        assert_eq!(stored_save(&storage), Some(newer_save()));
        assert_stale(&ctx);
    }

    #[test]
    fn a_page_opened_on_an_unreadable_save_still_saves() {
        let storage = PageStorage::default();
        storage
            .write(WEB_STORAGE_SAVE_KEY, "not a save")
            .expect("write");
        let mut ctx = open_tab(&storage);

        ctx.persist();

        assert_ne!(stored_save(&storage).as_deref(), Some("not a save"));
        assert!(!ctx.save_read_only);
    }

    #[test]
    fn a_stale_tab_can_neither_reset_nor_import() {
        let storage = saved_storage();
        let mut resetting = open_tab(&storage);
        let mut importing = open_tab(&storage);
        let mut newer = open_tab(&storage);
        gain_wood(&mut newer, 9);
        newer.persist();
        newer.export_backup().expect("export");
        let kept = stored_save(&storage);
        gain_wood(&mut resetting, 2);
        gain_wood(&mut importing, 4);
        let reset_wood = resetting.city.resources.wood;
        let import_wood = importing.city.resources.wood;

        assert!(!resetting.reset_saga());
        assert_eq!(importing.import_backup(), Err(NOTICE_SAVE_OTHER_TAB));

        assert_eq!(stored_save(&storage), kept);
        assert_eq!(resetting.city.resources.wood, reset_wood);
        assert_eq!(importing.city.resources.wood, import_wood);
        assert_stale(&resetting);
        assert_stale(&importing);
        let mut fresh = open_tab(&storage);
        assert_eq!(fresh.import_backup(), Ok(()));
        assert!(fresh.reset_saga());
        assert_ne!(stored_save(&storage), kept);
    }

    #[test]
    fn an_export_keeps_the_backup_of_another_tab() {
        let storage = saved_storage();
        let mut first = open_tab(&storage);
        let mut second = open_tab(&storage);
        second.export_backup().expect("export");
        let kept = stored_backup(&storage);
        gain_wood(&mut first, 6);

        assert_eq!(first.export_backup(), Err(NOTICE_BACKUP_OTHER_TAB));
        assert_eq!(stored_backup(&storage), kept);
    }

    #[test]
    fn a_refused_import_does_not_let_the_tab_replace_the_backup() {
        let newer_backup = newer_save();
        for backup in [None, Some(newer_backup.as_str())] {
            let storage = saved_storage();
            let mut older = open_tab(&storage);
            let mut newer = open_tab(&storage);
            newer.export_backup().expect("export");
            if let Some(raw) = backup {
                storage.write(WEB_STORAGE_BACKUP_KEY, raw).expect("write");
            } else {
                gain_wood(&mut newer, 7);
                newer.persist();
            }
            let kept = stored_backup(&storage);

            assert!(older.import_backup().is_err());

            assert_eq!(older.export_backup(), Err(NOTICE_BACKUP_OTHER_TAB));
            assert_eq!(stored_backup(&storage), kept);
        }
    }

    #[test]
    fn a_tab_can_replace_the_backup_it_imported() {
        let storage = saved_storage();
        let mut ctx = open_tab(&storage);
        open_tab(&storage).export_backup().expect("export");

        ctx.import_backup().expect("import");
        gain_wood(&mut ctx, 6);
        let imported = stored_backup(&storage);

        ctx.export_backup().expect("export");
        assert_ne!(stored_backup(&storage), imported);
    }

    #[test]
    fn one_tab_can_export_twice() {
        let storage = saved_storage();
        let mut ctx = open_tab(&storage);
        ctx.export_backup().expect("first export");
        let first = stored_backup(&storage);
        gain_wood(&mut ctx, 6);

        ctx.export_backup().expect("second export");

        assert_ne!(stored_backup(&storage), first);
    }

    #[test]
    fn a_tab_made_read_only_by_another_one_can_still_export() {
        let storage = saved_storage();
        let mut older = open_tab(&storage);
        let mut newer = open_tab(&storage);
        gain_wood(&mut newer, 7);
        newer.persist();
        older.persist();
        assert_stale(&older);

        assert!(older.export_backup().is_ok());
        assert!(stored_backup(&storage).is_some());
    }

    #[test]
    fn a_tab_which_loaded_nothing_still_exports_nothing_after_another_tab_saved() {
        let storage = PageStorage::default();
        storage
            .write(WEB_STORAGE_SAVE_KEY, &newer_save())
            .expect("write");
        let mut ctx = open_tab(&storage);
        assert_eq!(ctx.save_read_only_cause, Some(ReadOnlyCause::NewerVersion));
        storage
            .write(WEB_STORAGE_SAVE_KEY, "another save")
            .expect("write");

        assert!(!ctx.reset_saga());

        assert_stale(&ctx);
        assert_eq!(ctx.export_backup(), Err(NOTICE_BACKUP_READ_ONLY));
        assert_eq!(stored_backup(&storage), None);
    }

    #[test]
    fn a_tab_saves_again_after_the_storage_is_cleared() {
        let storage = saved_storage();
        let mut ctx = open_tab(&storage);
        storage.clear();

        ctx.persist();

        assert!(stored_save(&storage).is_some());
        assert!(!ctx.save_read_only);
    }

    #[test]
    fn a_failing_read_writes_nothing_and_keeps_the_session_writable() {
        let storage = saved_storage();
        let mut ctx = open_tab(&storage);
        let kept = stored_save(&storage);
        gain_wood(&mut ctx, 8);
        storage.set_fail_reads(true);

        ctx.persist();
        assert!(!ctx.reset_saga());

        assert_eq!(
            ctx.status_notice_key.as_deref(),
            Some(NOTICE_SAVE_READ_ONLY)
        );
        assert!(!ctx.save_read_only);
        storage.set_fail_reads(false);
        assert_eq!(stored_save(&storage), kept);
        ctx.persist();
        assert_ne!(stored_save(&storage), kept);
    }

    /// One frame of the watcher over the tab. Returns true when it marked the context changed.
    fn watch_one_frame(ctx: GameContext) -> (App, bool) {
        let mut app = App::new();
        app.insert_resource(ctx).add_systems(Update, watch_web_save);
        let before = app.world().resource_ref::<GameContext>().last_changed();
        app.update();
        let after = app.world().resource_ref::<GameContext>().last_changed();
        (app, before != after)
    }

    #[test]
    fn the_watcher_stops_a_stale_tab_before_it_writes() {
        let storage = saved_storage();
        let older = open_tab(&storage);
        let mut newer = open_tab(&storage);
        gain_wood(&mut newer, 7);
        newer.persist();

        let (app, changed) = watch_one_frame(older);

        assert_stale(app.world().resource::<GameContext>());
        assert!(changed);
    }

    #[test]
    fn the_watcher_leaves_an_up_to_date_tab_alone() {
        let storage = saved_storage();

        let (app, changed) = watch_one_frame(open_tab(&storage));

        assert!(!app.world().resource::<GameContext>().save_read_only);
        assert!(!changed);
    }
}
