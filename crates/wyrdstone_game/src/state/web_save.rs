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
//! last read or wrote and never replaces a save that changed since. A stored save the page
//! could not use is copied before anything replaces it.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bevy::prelude::*;
use wyrdstone_core::SaveData;

use super::{
    has_saved_progress, now_unix_secs, GameContext, ReadOnlyCause, NOTICE_BACKUP_OTHER_TAB,
    NOTICE_SAVE_NEWER_VERSION, NOTICE_SAVE_NO_COPY, NOTICE_SAVE_OTHER_TAB, NOTICE_SAVE_READ_ONLY,
    NOTICE_SAVE_WRITE_FAILED, NOTICE_UNREADABLE_BACKED_UP,
};

/// Primary save key in browser `localStorage`.
const WEB_STORAGE_SAVE_KEY: &str = "wyrdstone_save_v5";
/// Backup save key in browser `localStorage`.
const WEB_STORAGE_BACKUP_KEY: &str = "wyrdstone_backup_v5";
/// Copies of the saves which could not be used: a JSON array of the raw texts, oldest first.
const WEB_STORAGE_COPIES_KEY: &str = "wyrdstone_save_copies";
/// Copies kept, the storage of a browser being small.
const WEB_SAVE_COPIES_MAX: usize = 3;
/// Notice shown when the backup cannot be written or read.
const NOTICE_BACKUP_ERROR: &str = "city.panel.backup.error";
/// Notice shown when an unreadable save was copied and the exported backup was restored.
const NOTICE_UNREADABLE_EXPORT_RESTORED: &str = "save.notice.unreadable_export_restored";
/// Text added to the celebration once New Saga or Import replaced a save which was copied.
const NOTICE_REPLACED_COPIED: &str = "save.notice.replaced_copied";
/// Shortest time the celebration stays once it tells of that copy.
const REPLACED_COPIED_DURATION_SECS: f32 = 6.0;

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
    /// Keys whose writes fail, as they do once the storage is full.
    refused_writes: Vec<String>,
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
        let mut store = self.store();
        if store.refused_writes.iter().any(|refused| refused == key) {
            return Err("write failure".to_string());
        }
        store.items.insert(key.to_string(), value.to_string());
        Ok(())
    }

    /// Makes every read fail, or work again.
    fn set_fail_reads(&self, fail: bool) {
        self.store().fail_reads = fail;
    }

    /// Makes the writes of one key fail, or work again.
    fn set_fail_writes(&self, key: &str, fail: bool) {
        let mut store = self.store();
        store.refused_writes.retain(|refused| refused != key);
        if fail {
            store.refused_writes.push(key.to_string());
        }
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
    /// Told to the player once the unreadable save is copied.
    copied_notice: Option<&'static str>,
    /// A replaced save was copied and the player is not told yet.
    copy_kept: bool,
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

/// Adds the text to the copies, unless it is already one of them. A single write, so a full
/// storage leaves the previous copies as they were.
fn keep_copy(storage: &PageStorage, raw: &str) -> Result<(), String> {
    let mut copies = match storage.read(WEB_STORAGE_COPIES_KEY)? {
        None => Vec::new(),
        // A list which cannot be read is kept too, as an entry of the new one.
        Some(stored) => {
            serde_json::from_str::<Vec<String>>(&stored).unwrap_or_else(|_| vec![stored])
        }
    };
    if copies.iter().any(|copy| copy == raw) {
        return Ok(());
    }
    copies.push(raw.to_string());
    let excess = copies.len().saturating_sub(WEB_SAVE_COPIES_MAX);
    copies.drain(..excess);
    let json = serde_json::to_string(&copies)
        .map_err(|e| format!("Failed to serialize the save copies: {e}"))?;
    storage.write(WEB_STORAGE_COPIES_KEY, &json)
}

/// Reads the save as the page opens. The raw texts are kept whether or not they parse, so an
/// unreadable save does not lock the page at every reload: it is copied, and the page stays
/// writable. Without a copy it is read-only until one can be made.
pub(super) fn load(storage: &PageStorage) -> WebLoad {
    let raw_save = storage.read(WEB_STORAGE_SAVE_KEY).ok().flatten();
    let raw_backup = storage.read(WEB_STORAGE_BACKUP_KEY).ok().flatten();
    let mut load = WebLoad {
        web: WebSave {
            seen_save: raw_save.clone(),
            seen_backup: raw_backup.clone(),
            #[cfg(not(target_arch = "wasm32"))]
            storage: Some(storage.clone()),
            ..default()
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
                load.saved = backup();
                let notice = if load.saved.is_some() {
                    NOTICE_UNREADABLE_EXPORT_RESTORED
                } else {
                    NOTICE_UNREADABLE_BACKED_UP
                };
                load.web.copied_notice = Some(notice);
                match keep_copy(storage, raw) {
                    Ok(()) => load.status_notice_key = Some(notice.to_string()),
                    Err(err) => {
                        error!("Wyrdstone unreadable web save could not be copied: {err}");
                        load.save_read_only = true;
                        load.save_read_only_cause = Some(ReadOnlyCause::NotCopied);
                        load.status_notice_key = Some(NOTICE_SAVE_NO_COPY.to_string());
                        load.save_read_only_has_progress = load.saved.is_some();
                    }
                }
                return load;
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

    /// Copies the stored save before it is replaced, when this page neither loaded nor wrote
    /// it. Returns true when there was such a save.
    fn keep_unverified_save(&self, storage: &PageStorage) -> Result<bool, String> {
        if self.save_file_verified {
            return Ok(false);
        }
        let Some(stored) = storage.read(WEB_STORAGE_SAVE_KEY)? else {
            return Ok(false);
        };
        keep_copy(storage, &stored)?;
        Ok(true)
    }

    /// Writes the save, unless the session is read-only or another page changed it. A session
    /// read-only for want of a copy tries the copy again, and resumes once it is made. A failed
    /// read or write refuses this write only.
    pub(super) fn write_web_save(&mut self, storage: &PageStorage) -> Result<(), String> {
        if self.save_read_only && self.save_read_only_cause != Some(ReadOnlyCause::NotCopied) {
            self.status_notice_key = self.save_read_only_notice().map(str::to_string);
            return Err("web save is read-only".to_string());
        }
        if self.find_save_changed_elsewhere(storage)? {
            return Err("web save was changed by another page".to_string());
        }
        match self.keep_unverified_save(storage) {
            Ok(copied) => {
                if self.save_read_only {
                    self.save_read_only = false;
                    self.save_read_only_cause = None;
                    self.save_read_only_has_progress = false;
                    if copied {
                        self.status_notice_key = self.web.copied_notice.map(str::to_string);
                    } else if self.status_notice_key.as_deref() == Some(NOTICE_SAVE_NO_COPY) {
                        // The storage was cleared: only the read-only notice is obsolete.
                        self.status_notice_key = None;
                    }
                }
            }
            Err(err) => {
                if !self.save_read_only {
                    self.save_read_only = true;
                    self.save_read_only_cause = Some(ReadOnlyCause::NotCopied);
                    self.save_read_only_has_progress = true;
                }
                self.status_notice_key = Some(NOTICE_SAVE_NO_COPY.to_string());
                return Err(err);
            }
        }
        let json = self
            .build_save_snapshot()
            .to_json()
            .map_err(|e| format!("Failed to serialize web save: {e}"))?;
        if let Err(err) = storage.write(WEB_STORAGE_SAVE_KEY, &json) {
            self.status_notice_key = Some(NOTICE_SAVE_WRITE_FAILED.to_string());
            return Err(err);
        }
        if self.status_notice_key.as_deref() == Some(NOTICE_SAVE_WRITE_FAILED) {
            // Some screens do not draw it: it must not be told once the save is written.
            self.status_notice_key = None;
        }
        self.web.seen_save = Some(json);
        self.save_file_verified = true;
        if has_saved_progress(&self.city, self.tutorial_step) {
            self.has_existing_save = true;
        }
        Ok(())
    }

    /// Allows New Saga and Import only while no other page changed the save, and once a save
    /// this page could not use is copied.
    pub(super) fn check_web_replace(&mut self, storage: &PageStorage) -> Result<(), &'static str> {
        match self.find_save_changed_elsewhere(storage) {
            Ok(false) => match self.keep_unverified_save(storage) {
                Ok(kept) => {
                    self.web.copy_kept = kept;
                    Ok(())
                }
                Err(err) => {
                    error!("Wyrdstone web save could not be copied before replacing it: {err}");
                    self.status_notice_key = Some(NOTICE_SAVE_NO_COPY.to_string());
                    Err(NOTICE_SAVE_NO_COPY)
                }
            },
            Ok(true) => Err(NOTICE_SAVE_OTHER_TAB),
            Err(err) => {
                error!("Wyrdstone web save could not be checked before replacing it: {err}");
                self.status_notice_key = Some(NOTICE_SAVE_READ_ONLY.to_string());
                Err(NOTICE_SAVE_READ_ONLY)
            }
        }
    }

    /// Adds to the celebration that the replaced save was copied, once per copy. Says nothing
    /// when the write failed: that save is then still in place.
    pub(super) fn announce_kept_web_copy(&mut self) {
        if !std::mem::take(&mut self.web.copy_kept) || !self.save_file_verified {
            return;
        }
        let told = self.data.i18n.t(NOTICE_REPLACED_COPIED).to_string();
        self.celebration_message = Some(match self.celebration_message.take() {
            Some(message) => format!("{message} {told}"),
            None => told,
        });
        self.celebration_timer_secs = self
            .celebration_timer_secs
            .max(REPLACED_COPIED_DURATION_SECS);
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
    use wyrdstone_core::Language;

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

    /// True when the raw text is still stored, as a value or inside a list of texts.
    fn is_kept(storage: &PageStorage, raw: &str) -> bool {
        storage.store().items.values().any(|value| {
            value == raw
                || serde_json::from_str::<Vec<String>>(value)
                    .is_ok_and(|texts| texts.iter().any(|text| text == raw))
        })
    }

    #[test]
    fn an_unreadable_save_is_copied_before_it_is_replaced() {
        let storage = PageStorage::default();
        storage
            .write(WEB_STORAGE_SAVE_KEY, "not a save")
            .expect("write");
        let mut ctx = open_tab(&storage);

        ctx.persist();

        assert_ne!(stored_save(&storage).as_deref(), Some("not a save"));
        assert!(is_kept(&storage, "not a save"), "unreadable save lost");
    }

    #[test]
    fn new_saga_and_import_copy_a_newer_save_before_replacing_it() {
        let reset: fn(&mut GameContext) -> bool = GameContext::reset_saga;
        let import: fn(&mut GameContext) -> bool = |ctx| ctx.import_backup().is_ok();
        let mut lost = Vec::new();
        for (name, act) in [("new saga", reset), ("import", import)] {
            let storage = saved_storage();
            open_tab(&storage).export_backup().expect("export");
            storage
                .write(WEB_STORAGE_SAVE_KEY, &newer_save())
                .expect("write");
            let mut ctx = open_tab(&storage);

            assert!(act(&mut ctx), "{name} refused");

            assert_ne!(stored_save(&storage), Some(newer_save()), "{name}");
            if !is_kept(&storage, &newer_save()) {
                lost.push(name);
            }
        }
        assert!(lost.is_empty(), "newer save lost by {lost:?}");
    }

    const UNREADABLE: &str = "not a save";

    fn stored_copies(storage: &PageStorage) -> Vec<String> {
        storage
            .read(WEB_STORAGE_COPIES_KEY)
            .expect("storage reads")
            .map(|json| serde_json::from_str(&json).expect("a list of texts"))
            .unwrap_or_default()
    }

    /// A storage whose save cannot be parsed, with an exported backup holding `wood` if any.
    fn unreadable_storage(exported_wood: Option<u32>) -> PageStorage {
        let storage = PageStorage::default();
        if let Some(wood) = exported_wood {
            let mut ctx = open_tab(&storage);
            ctx.city.resources.wood = wood;
            ctx.export_backup().expect("export");
        }
        storage
            .write(WEB_STORAGE_SAVE_KEY, UNREADABLE)
            .expect("write");
        storage
    }

    fn assert_not_copied(ctx: &GameContext) {
        assert!(ctx.save_read_only);
        assert_eq!(ctx.save_read_only_cause, Some(ReadOnlyCause::NotCopied));
        assert_eq!(ctx.status_notice_key.as_deref(), Some(NOTICE_SAVE_NO_COPY));
    }

    #[test]
    fn an_unreadable_save_is_copied_as_the_page_opens() {
        for (exported_wood, notice) in [
            (None, NOTICE_UNREADABLE_BACKED_UP),
            (Some(4321), NOTICE_UNREADABLE_EXPORT_RESTORED),
        ] {
            let storage = unreadable_storage(exported_wood);

            let ctx = open_tab(&storage);

            assert_eq!(stored_copies(&storage), [UNREADABLE]);
            assert_eq!(ctx.status_notice_key.as_deref(), Some(notice));
            assert!(!ctx.save_read_only);
            if let Some(wood) = exported_wood {
                assert_eq!(ctx.city.resources.wood, wood);
            }
            open_tab(&storage);
            assert_eq!(stored_copies(&storage), [UNREADABLE], "copied twice");
        }
    }

    #[test]
    fn without_a_copy_nothing_replaces_an_unreadable_save() {
        for (exported_wood, notice) in [
            (None, NOTICE_UNREADABLE_BACKED_UP),
            (Some(4321), NOTICE_UNREADABLE_EXPORT_RESTORED),
        ] {
            let storage = unreadable_storage(exported_wood);
            storage.set_fail_writes(WEB_STORAGE_COPIES_KEY, true);
            let mut ctx = open_tab(&storage);
            assert_not_copied(&ctx);
            let wood = ctx.city.resources.wood;

            ctx.persist();
            assert!(!ctx.reset_saga());
            if exported_wood.is_some() {
                assert_eq!(ctx.import_backup(), Err(NOTICE_SAVE_NO_COPY));
            } else {
                assert!(ctx.import_backup().is_err());
            }

            assert_not_copied(&ctx);
            assert_eq!(stored_save(&storage).as_deref(), Some(UNREADABLE));
            assert_eq!(ctx.city.resources.wood, wood);

            storage.set_fail_writes(WEB_STORAGE_COPIES_KEY, false);
            ctx.persist();

            assert!(!ctx.save_read_only);
            assert_eq!(ctx.status_notice_key.as_deref(), Some(notice));
            assert_eq!(stored_copies(&storage), [UNREADABLE]);
            assert_ne!(stored_save(&storage).as_deref(), Some(UNREADABLE));
        }
    }

    #[test]
    fn a_copy_which_disappeared_is_made_again_before_the_first_save() {
        let storage = unreadable_storage(None);
        let mut ctx = open_tab(&storage);
        storage.write(WEB_STORAGE_COPIES_KEY, "[]").expect("write");
        storage.set_fail_writes(WEB_STORAGE_COPIES_KEY, true);

        ctx.persist();

        assert_not_copied(&ctx);
        assert_eq!(stored_save(&storage).as_deref(), Some(UNREADABLE));
        storage.set_fail_writes(WEB_STORAGE_COPIES_KEY, false);
        ctx.persist();
        assert_eq!(stored_copies(&storage), [UNREADABLE]);
        assert!(!ctx.save_read_only);
    }

    #[test]
    fn a_tab_without_a_copy_leaves_the_save_of_another_tab() {
        let storage = unreadable_storage(None);
        storage.set_fail_writes(WEB_STORAGE_COPIES_KEY, true);
        let mut ctx = open_tab(&storage);
        let good = stored_save(&saved_storage()).expect("a save");
        storage.write(WEB_STORAGE_SAVE_KEY, &good).expect("write");
        storage.set_fail_writes(WEB_STORAGE_COPIES_KEY, false);

        ctx.persist();

        assert_stale(&ctx);
        assert_eq!(stored_save(&storage), Some(good));
        assert!(stored_copies(&storage).is_empty());
    }

    #[test]
    fn a_tab_without_a_copy_saves_after_the_storage_is_cleared() {
        let storage = unreadable_storage(None);
        storage.set_fail_writes(WEB_STORAGE_COPIES_KEY, true);
        let mut ctx = open_tab(&storage);
        storage.clear();

        ctx.persist();

        assert!(stored_save(&storage).is_some());
        assert!(stored_copies(&storage).is_empty());
        assert!(!ctx.save_read_only);
        assert_eq!(ctx.status_notice_key, None);
    }

    /// A page opened on a save from a newer game, with an exported backup.
    fn newer_storage() -> PageStorage {
        let storage = saved_storage();
        open_tab(&storage).export_backup().expect("export");
        storage
            .write(WEB_STORAGE_SAVE_KEY, &newer_save())
            .expect("write");
        storage
    }

    #[test]
    fn without_a_copy_a_newer_save_is_not_replaced() {
        let storage = newer_storage();
        let mut ctx = open_tab(&storage);
        storage.set_fail_writes(WEB_STORAGE_COPIES_KEY, true);
        gain_wood(&mut ctx, 3);
        let wood = ctx.city.resources.wood;

        assert!(!ctx.reset_saga());
        assert_eq!(ctx.status_notice_key.as_deref(), Some(NOTICE_SAVE_NO_COPY));
        assert_eq!(ctx.import_backup(), Err(NOTICE_SAVE_NO_COPY));

        assert_eq!(stored_save(&storage), Some(newer_save()));
        assert_eq!(ctx.city.resources.wood, wood);
        assert_eq!(ctx.save_read_only_cause, Some(ReadOnlyCause::NewerVersion));
    }

    #[test]
    fn the_player_is_told_once_that_the_replaced_save_was_copied() {
        let mut ctx = open_tab(&newer_storage());
        let told = ctx.data.i18n.t(NOTICE_REPLACED_COPIED).to_string();

        assert!(ctx.reset_saga());

        assert_eq!(ctx.celebration_message, Some(told.clone()));
        assert!(ctx.celebration_timer_secs >= REPLACED_COPIED_DURATION_SECS);

        let mut ctx = open_tab(&newer_storage());
        ctx.import_backup().expect("import");
        ctx.celebration_message = Some("imported".to_string());
        ctx.announce_kept_copy();
        ctx.announce_kept_copy();

        assert_eq!(ctx.celebration_message, Some(format!("imported {told}")));

        let storage = newer_storage();
        let mut ctx = open_tab(&storage);
        storage.set_fail_writes(WEB_STORAGE_SAVE_KEY, true);
        assert!(ctx.reset_saga());

        assert_eq!(stored_save(&storage), Some(newer_save()));
        assert_eq!(ctx.celebration_message, None, "nothing was replaced");
        assert_eq!(
            ctx.status_notice_key.as_deref(),
            Some(NOTICE_SAVE_WRITE_FAILED)
        );
    }

    #[test]
    fn a_good_save_is_replaced_without_a_copy() {
        let storage = saved_storage();
        let mut ctx = open_tab(&storage);
        ctx.export_backup().expect("export");

        ctx.persist();
        ctx.import_backup().expect("import");
        ctx.announce_kept_copy();
        assert_eq!(ctx.celebration_message, None);
        assert!(ctx.reset_saga());

        assert!(stored_copies(&storage).is_empty());
        assert_eq!(ctx.celebration_message, None);
    }

    #[test]
    fn only_the_latest_copies_are_kept() {
        let storage = PageStorage::default();
        let texts: Vec<String> = (0..=WEB_SAVE_COPIES_MAX).map(|i| i.to_string()).collect();

        for text in &texts {
            keep_copy(&storage, text).expect("copy");
        }

        assert_eq!(stored_copies(&storage), texts[1..]);
    }

    #[test]
    fn a_copies_list_which_is_not_a_list_is_kept() {
        let storage = PageStorage::default();
        storage
            .write(WEB_STORAGE_COPIES_KEY, "not a list")
            .expect("write");

        keep_copy(&storage, UNREADABLE).expect("copy");

        assert_eq!(stored_copies(&storage), ["not a list", UNREADABLE]);
    }

    #[test]
    fn a_refused_save_is_told_and_tried_again() {
        let storage = saved_storage();
        let mut ctx = open_tab(&storage);
        let kept = stored_save(&storage);
        gain_wood(&mut ctx, 8);
        storage.set_fail_writes(WEB_STORAGE_SAVE_KEY, true);

        ctx.persist();

        assert_eq!(
            ctx.status_notice_key.as_deref(),
            Some(NOTICE_SAVE_WRITE_FAILED)
        );
        assert!(!ctx.save_read_only);
        assert_eq!(stored_save(&storage), kept);
        storage.set_fail_writes(WEB_STORAGE_SAVE_KEY, false);
        ctx.persist();
        assert_ne!(stored_save(&storage), kept);
        assert_eq!(ctx.status_notice_key, None, "the save is no longer refused");
    }

    #[test]
    fn a_save_leaves_the_other_notices_pending() {
        let mut ctx = open_tab(&saved_storage());
        ctx.status_notice_key = Some(NOTICE_BACKUP_OTHER_TAB.to_string());

        ctx.persist();

        assert_eq!(
            ctx.status_notice_key.as_deref(),
            Some(NOTICE_BACKUP_OTHER_TAB)
        );
    }

    #[test]
    fn every_copy_notice_is_translated() {
        let mut ctx = GameContext::for_tests();
        for language in [Language::En, Language::Fr] {
            ctx.data.i18n.set_language(language);
            for key in [
                NOTICE_UNREADABLE_EXPORT_RESTORED,
                NOTICE_REPLACED_COPIED,
                NOTICE_SAVE_NO_COPY,
                NOTICE_SAVE_WRITE_FAILED,
            ] {
                assert_ne!(ctx.data.i18n.t(key), key, "{language:?}");
            }
        }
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
